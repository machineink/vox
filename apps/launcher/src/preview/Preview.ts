// The editor's turntable: the character idling with what it wears, on a patch of floor, turning by
// itself (drag to turn it). Adapted from the website's (apps/site/src/features/character/preview.ts)
// with one difference that matters here: the page may fetch nothing, so each GLB comes from Rust
// (`catalogueFile`) as bytes and is parsed, not loaded by URL. Placement is placement.ts.

import * as THREE from "three";
import { GLTFLoader, type GLTF } from "three/examples/jsm/loaders/GLTFLoader.js";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { catalogueFile } from "../api";
import { OUTFIT_JOINTS, bareTop, hangsOn, fitFor, outfitFile, placeFor, shapeFor, type HeadFit, type Worn } from "./placement";

export class Preview {
  private readonly cache = new Map<string, Promise<GLTF>>();
  private readonly loader = new GLTFLoader();
  private readonly renderer: THREE.WebGLRenderer;
  private readonly scene = new THREE.Scene();
  private readonly camera = new THREE.PerspectiveCamera(30, 1, 0.1, 50);
  private readonly controls: OrbitControls;
  private readonly timer = new THREE.Timer();
  private readonly resizer: ResizeObserver;
  private mixer: THREE.AnimationMixer | null = null;
  private current: THREE.Object3D | null = null;
  private framed = false;
  private want = 0;
  private gone = false;

  /** Throws when there is no WebGL: the caller shows the portrait instead. */
  constructor(
    private readonly canvas: HTMLCanvasElement,
    private readonly fits: Record<string, HeadFit> = {},
    private readonly bare: Record<string, number> = {},
    private readonly shapes: Record<string, string> = {},
  ) {
    const r = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true });
    r.setPixelRatio(Math.min(devicePixelRatio, 2));
    r.outputColorSpace = THREE.SRGBColorSpace;
    r.toneMapping = THREE.ACESFilmicToneMapping;
    r.shadowMap.enabled = true;
    this.renderer = r;
    this.camera.position.set(1.6, 1.45, 4.2);
    const c = new OrbitControls(this.camera, canvas);
    c.target.set(0, 0.95, 0);
    c.enablePan = false;
    c.enableZoom = false;
    c.maxPolarAngle = Math.PI * 0.55;
    c.autoRotate = !matchMedia("(prefers-reduced-motion: reduce)").matches;
    c.autoRotateSpeed = 1.2;
    this.controls = c;
    this.scene.add(new THREE.HemisphereLight(0xf4f7ff, 0xc9cfdc, 2.2));
    const sun = new THREE.DirectionalLight(0xffffff, 2.4);
    sun.position.set(2.5, 5, 3);
    sun.castShadow = true;
    sun.shadow.mapSize.set(1024, 1024);
    sun.shadow.camera.left = sun.shadow.camera.bottom = -2;
    sun.shadow.camera.right = sun.shadow.camera.top = 2;
    this.scene.add(sun);
    const floor = new THREE.Mesh(
      new THREE.CircleGeometry(1.6, 64),
      new THREE.MeshStandardMaterial({ color: 0x343b4f, roughness: 0.4 }),
    );
    floor.rotation.x = -Math.PI / 2;
    floor.receiveShadow = true;
    this.scene.add(floor);
    this.resizer = new ResizeObserver(() => this.resize());
    this.resizer.observe(canvas);
    this.resize();
    r.setAnimationLoop((t) => this.frame(t));
  }

  /** Stop drawing and let go of the GPU. */
  dispose() {
    this.gone = true;
    this.want += 1;
    this.renderer.setAnimationLoop(null);
    this.resizer.disconnect();
    this.controls.dispose();
    this.scene.traverse((o) => {
      if (o instanceof THREE.Mesh) {
        o.geometry.dispose();
        for (const m of Array.isArray(o.material) ? o.material : [o.material]) m.dispose();
      }
    });
    this.renderer.dispose();
  }

  private resize() {
    const w = this.canvas.clientWidth || 260;
    const h = this.canvas.clientHeight || 340;
    this.renderer.setSize(w, h, false);
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
  }

  /** One GLB, from Rust as bytes; kept so a model is parsed once. A failure is not kept. */
  private load(file: string): Promise<GLTF> {
    let p = this.cache.get(file);
    if (!p) {
      p = catalogueFile(file).then((bytes) => this.loader.parseAsync(bytes, ""));
      this.cache.set(file, p);
      p.catch(() => this.cache.delete(file));
    }
    return p;
  }

  /** Show `model` wearing `worn`. Rejects if a file cannot be had; a newer call wins over an older. */
  async show(model: string, worn: Worn[]) {
    const ticket = ++this.want;
    const gltf = await this.load(model);
    // an item that cannot be had is left off: the character still shows. A body item is the file
    // for this character's body shape.
    const got = await Promise.all(
      worn.map((w) => {
        const file = w.slot === "body" ? outfitFile(w.files, shapeFor(this.shapes, model), w.file) : w.file;
        return this.load(file).then(
          (g) => ({ ...w, g }),
          (err: unknown) => {
            console.warn("no 3D model for", file, err);
            return null;
          },
        );
      }),
    );
    const items = got.filter((x) => x !== null);
    if (ticket !== this.want || this.gone) return;
    if (this.current) this.scene.remove(this.current);
    // a fresh copy each time, so what it wore before is gone
    const body = gltf.scene.clone(true);
    castShadows(body);
    this.mixer = new THREE.AnimationMixer(body);
    const idle = gltf.animations.find((a) => a.name === "Idle") ?? gltf.animations[0];
    if (idle) this.mixer.clipAction(idle).play();
    const fit = fitFor(this.fits, model);
    const head = body.getObjectByName("Head");
    const hand = hangsOn(body, "Hand_R");
    const top = bareTop(this.bare, model, items.some((it) => it.slot === "hat"));
    // a character with its own cap takes it off for a hat: its bare head is under it
    const bare = body.getObjectByName("Head_bare");
    if (bare) bare.visible = top !== undefined;
    if (bare?.visible && head instanceof THREE.Mesh) {
      const m = (head.material as THREE.Material).clone();
      m.visible = false;
      head.material = m;
    }
    for (const it of items) {
      if (it.slot === "body") {
        // one scene per joint, each on its own bone at the origin. The Head scene is left off: the
        // head's things are the hat and face pieces, placed apart.
        it.g.scenes.forEach((scene, i) => {
          const joint = OUTFIT_JOINTS[i];
          const bone = joint && i !== 1 ? hangsOn(body, joint) : undefined;
          if (!bone) return;
          const layer = scene.clone(true);
          castShadows(layer);
          bone.add(layer);
        });
        continue;
      }
      const place = placeFor(it, fit, bare?.visible ? top : undefined);
      const part = place.part === "head" ? hangsOn(body, "Head") : hand;
      if (!part) continue;
      const thing = it.g.scene.clone(true);
      castShadows(thing);
      thing.position.set(...place.position);
      thing.scale.setScalar(place.scale);
      part.add(thing);
    }
    this.current = body;
    this.scene.add(body);
    this.frameOn(body);
  }

  /**
   * Aims the camera at the whole character, from the side it is already on: a taller or wider one
   * than the last is not cut off, and what the player has turned the view to is kept.
   */
  private frameOn(body: THREE.Object3D) {
    const box = new THREE.Box3().setFromObject(body);
    const h = Math.max(box.max.y - box.min.y, 0.1);
    const dir = this.framed
      ? this.camera.position.clone().sub(this.controls.target).normalize()
      : new THREE.Vector3(0.38, 0.2, 0.92).normalize();
    this.framed = true;
    // a little above the middle, and room above and below for the arms and a tall hat
    const target = new THREE.Vector3(0, box.min.y + h * 0.52, 0);
    const d = (h * 0.75) / Math.tan((this.camera.fov * Math.PI) / 360);
    this.controls.target.copy(target);
    this.camera.position.copy(target).addScaledVector(dir, d);
    this.controls.update();
  }

  private frame(time: number) {
    // the tab is kept mounted behind other pages: draw nothing while it is not shown
    if (this.canvas.clientWidth === 0 || this.canvas.clientHeight === 0) {
      this.timer.update(time);
      return;
    }
    this.timer.update(time);
    const dt = Math.min(this.timer.getDelta(), 0.1);
    this.mixer?.update(dt);
    this.controls.update();
    this.renderer.render(this.scene, this.camera);
  }
}

function castShadows(o: THREE.Object3D) {
  o.traverse((x) => {
    if (x instanceof THREE.Mesh) x.castShadow = true;
  });
}

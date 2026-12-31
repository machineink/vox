// The character maker's turntable: your character, idling, with what you wear, standing on a
// patch of the Void's floor. Hats and face pieces sit on the head and held things in the right
// hand, placed as the game places them (data/head_fit.json, data/bare_heads.json).

import * as THREE from "three";
import { GLTFLoader, type GLTF } from "three/examples/jsm/loaders/GLTFLoader.js";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { Slot } from "../../api/types";
import { OUTFIT_JOINTS, hangsOn, outfitFile, shapeFor, type Shape } from "./outfit";

export interface HeadFit {
  top: number;
  width: number;
  front: number;
  eye_y: number;
  mouth_y: number;
}

export interface Worn {
  slot: Slot;
  id: string;
  file: string;
  /** a body outfit's file for each body shape */
  files?: Partial<Record<Shape, string>>;
}

const DEFAULT_FIT: HeadFit = { top: 0.62, width: 0.7, front: 0.31, eye_y: 0.25, mouth_y: 0.07 };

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
    const floor = new THREE.Mesh(new THREE.CircleGeometry(1.6, 64), new THREE.MeshStandardMaterial({ color: 0x26324d, roughness: 0.4 }));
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
    this.renderer.setAnimationLoop(null);
    this.resizer.disconnect();
    this.controls.dispose();
    this.renderer.dispose();
    // a page may open the preview many times: give the browser's WebGL context back now, not at some later GC
    this.renderer.forceContextLoss();
  }

  private resize() {
    const w = this.canvas.clientWidth || 300;
    const h = this.canvas.clientHeight || 375;
    this.renderer.setSize(w, h, false);
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
  }

  private load(file: string): Promise<GLTF> {
    let p = this.cache.get(file);
    if (!p) {
      p = this.loader.loadAsync(`/assets/${file}`);
      this.cache.set(file, p);
    }
    return p;
  }

  /** Show `model` wearing `worn`. */
  async show(model: string | null, worn: Worn[]) {
    if (!model) return;
    const ticket = ++this.want;
    const gltf = await this.load(model);
    const shape = shapeFor(this.shapes, model);
    // a body outfit is the GLB for this model's body shape; the other items have one file
    const items = await Promise.all(
      worn.map((w) => {
        const path = w.slot === "body" ? outfitFile(w.files, shape, w.file) : w.file;
        return this.load(path).then((g) => ({ ...w, g }));
      }),
    );
    if (ticket !== this.want) return; // something newer was asked for meanwhile
    if (this.current) this.scene.remove(this.current);
    // a fresh copy each time, so what it wore before is gone
    const body = gltf.scene.clone(true);
    castShadows(body);
    this.mixer = new THREE.AnimationMixer(body);
    const idle = gltf.animations.find((a) => a.name === "Idle") ?? gltf.animations[0];
    if (idle) this.mixer.clipAction(idle).play();
    const file = model.split("/").pop() ?? model;
    const fit = this.fits[file] ?? DEFAULT_FIT;
    const headScale = Math.min(1.35, Math.max(0.85, fit.width / 0.62));
    const head = body.getObjectByName("Head");
    const hand = hangsOn(body, "Hand_R");
    const brow = hangsOn(body, "Head");
    const hat = items.some((it) => it.slot === "hat");
    // a character with its own cap takes it off for a hat: its bare head is under it
    const bare = body.getObjectByName("Head_bare");
    const bareTop = this.bare[file];
    if (bare) bare.visible = hat && bareTop !== undefined;
    if (bare?.visible && head instanceof THREE.Mesh) {
      const m = (head.material as THREE.Material).clone();
      m.visible = false;
      head.material = m;
    }
    for (const it of items) {
      if (it.slot === "body") {
        attachOutfit(body, it.g);
        continue;
      }
      const thing = it.g.scene.clone(true);
      castShadows(thing);
      if (it.slot === "hat" && brow) {
        const top = bare?.visible && bareTop !== undefined ? bareTop : fit.top;
        thing.position.set(0, top - 0.01, 0);
        thing.scale.setScalar(headScale);
        brow.add(thing);
      } else if (it.slot === "face" && brow) {
        const y = it.id === "moustache" ? fit.mouth_y + 0.06 : it.id === "clown" ? (fit.eye_y + fit.mouth_y) / 2 : fit.eye_y;
        thing.position.set(0, y, fit.front + 0.005);
        thing.scale.setScalar(headScale);
        brow.add(thing);
      } else if (it.slot === "hand" && hand) {
        thing.position.set(0, -0.1, 0.05);
        hand.add(thing);
      }
    }
    this.current = body;
    this.scene.add(body);
    // frame all of them, a little above centre, from the side the view is on: a pixie and a giant both fit
    const box = new THREE.Box3().setFromObject(body);
    const h = Math.max(box.max.y - box.min.y, 0.1);
    const from = this.framed ? this.camera.position.clone().sub(this.controls.target).normalize() : new THREE.Vector3(0.38, 0.1, 0.92).normalize();
    this.framed = true;
    const d = (h * 0.62) / Math.tan((this.camera.fov * Math.PI) / 360);
    this.controls.target.set(0, box.min.y + h * 0.52, 0);
    this.camera.position.copy(this.controls.target).addScaledVector(from, d);
    this.controls.minDistance = d * 0.5;
    this.controls.maxDistance = d * 1.8;
    this.controls.update();
  }

  private frame(time: number) {
    this.timer.update(time);
    const dt = Math.min(this.timer.getDelta(), 0.1);
    this.mixer?.update(dt);
    this.controls.update();
    this.renderer.render(this.scene, this.camera);
  }
}

/**
 * One scene per joint, in OUTFIT_JOINTS order: each goes under its bone with no offset. The head
 * (scene 1) is left out: the outfit covers the body, and hats and face pieces sit on the head.
 */
function attachOutfit(body: THREE.Object3D, outfit: GLTF) {
  const n = Math.min(outfit.scenes.length, OUTFIT_JOINTS.length);
  for (let i = 0; i < n; i++) {
    const joint = OUTFIT_JOINTS[i];
    const scene = outfit.scenes[i];
    if (i === 1 || joint === undefined || !scene) continue;
    const bone = hangsOn(body, joint);
    if (!bone) continue;
    const part = scene.clone(true);
    part.position.set(0, 0, 0);
    part.scale.set(1, 1, 1);
    castShadows(part);
    bone.add(part);
  }
}

function castShadows(o: THREE.Object3D) {
  o.traverse((x) => {
    if (x instanceof THREE.Mesh) x.castShadow = true;
  });
}

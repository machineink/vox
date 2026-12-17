// Support bundles at the edge (docs/design/support-bundles.md, section 6): the caps, the fixed entry
// names and the zip check, which the Worker runs before it keeps a bundle. The check is pure (no
// reads from R2 or the network), so the rules can be tested alone. The names and caps are those of
// crates/vox-support/src/bundle.rs; support.test.ts reads that file and checks they still match.

/** The most a bundle may be, in bytes (2 MiB). */
export const SUPPORT_MAX = 2 * 1024 * 1024;
/** The most all of a bundle's entries may hold once unpacked (8 MiB). */
export const SUPPORT_UNPACKED_MAX = 8 * 1024 * 1024;
/** The most entries a bundle may hold. */
export const SUPPORT_ENTRIES_MAX = 16;

/** The fixed entry names, the manifest first (bundle.rs: MANIFEST, SUMMARY, LOG, LOG_PREV, PERF, CAPTURE, JOURNAL). */
export const FIXED_NAMES = ["manifest.json", "summary.txt", "log.txt", "log.prev.txt", "perf.json", "capture.json", "journal.jsonl"] as const;

/** `crash/<digits>.json`, or with `-<digits>` after: a stem of at most 40 characters that starts with a digit. */
const CRASH_NAME = /^crash\/[0-9][0-9-]{0,39}\.json$/;

/** A bundle's id: `S-` and eight crockford base32 characters (no I, L, O or U); upper case only. */
export const SUPPORT_ID = /^S-[0-9A-HJKMNP-TV-Z]{8}$/;

/** Whether `name` is one of the fixed entry names or a crash record's name. */
export function allowedName(name: string): boolean {
  return (FIXED_NAMES as readonly string[]).includes(name) || CRASH_NAME.test(name);
}

const EOCD_SIG = 0x06054b50; // "PK\x05\x06"
const CDIR_SIG = 0x02014b50; // "PK\x01\x02"
const LOCAL_SIG = 0x04034b50; // "PK\x03\x04"
const EOCD_LEN = 22;
const CDIR_LEN = 46;
const LOCAL_LEN = 30;
const METHOD_STORED = 0;
const METHOD_DEFLATE = 8;
const S_IFMT = 0o170000;
const S_IFLNK = 0o120000;

export type ZipCheck = { ok: true; entries: number; unpacked: number } | { ok: false; why: string };

interface Record {
  name: string;
  method: number;
  /** The bytes the entry takes in the file, as the central directory says. */
  csize: number;
  /** The unpacked size the entry declares. */
  usize: number;
  /** Where its data starts, from the local header. */
  dataAt: number;
}

/**
 * Checks a zip before the Worker keeps it: the magic, the end record (one disk, nothing after it
 * but its comment), the entry count (at most SUPPORT_ENTRIES_MAX), the central directory (it runs
 * exactly from its declared start to its declared end, each record a fixed name, once, no symlink,
 * no encryption, stored or deflated), each entry's local header and data inside the file before the
 * directory, the manifest first, and the contents: a stored entry's size must be its declared size,
 * and a deflated entry is inflated here, counting its bytes. The declared sizes are not trusted: an
 * entry that inflates to more or less than it says is refused, and the running total of what the
 * bundle unpacks to is capped at SUPPORT_UNPACKED_MAX. Nothing is kept on a failure.
 * zip64 is refused: no bundle this project writes needs it.
 *
 * Moderators open a bundle with the checked reader in crates/vox-support (`bundle::read`), not with
 * unzip: this check is the Worker's gate, not a reader for people.
 */
export async function checkZip(bytes: Uint8Array): Promise<ZipCheck> {
  const bad = (why: string): ZipCheck => ({ ok: false, why });
  if (bytes.byteLength < EOCD_LEN + 4) return bad("not a zip");
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (view.getUint32(0, true) !== LOCAL_SIG) return bad("not a zip");

  // the end record is the last one in the file, followed by a comment of at most 65535 bytes
  let eocd = -1;
  const floor = Math.max(0, bytes.byteLength - EOCD_LEN - 0xffff);
  for (let at = bytes.byteLength - EOCD_LEN; at >= floor; at--) {
    if (view.getUint32(at, true) === EOCD_SIG) {
      eocd = at;
      break;
    }
  }
  if (eocd < 0) return bad("no zip end record");
  // nothing may follow the end record but its comment: a reader that finds the record by its
  // signature and one that walks the directory by its size must see the same entries
  if (eocd + EOCD_LEN + view.getUint16(eocd + 20, true) !== bytes.byteLength) return bad("bytes follow the zip's end record");
  const disk = view.getUint16(eocd + 4, true);
  const dirDisk = view.getUint16(eocd + 6, true);
  const onDisk = view.getUint16(eocd + 8, true);
  const count = view.getUint16(eocd + 10, true);
  const dirSize = view.getUint32(eocd + 12, true);
  const dirAt = view.getUint32(eocd + 16, true);
  if (count === 0xffff || dirSize === 0xffffffff || dirAt === 0xffffffff) return bad("zip64 is not accepted");
  if (count === 0) return bad("no entries");
  if (count > SUPPORT_ENTRIES_MAX) return bad(`more than ${SUPPORT_ENTRIES_MAX} entries`);
  if (disk !== 0 || dirDisk !== 0 || onDisk !== count) return bad("a zip on more than one disk is not accepted");
  if (dirAt + dirSize > eocd) return bad("the central directory runs past its end");
  if (dirAt < LOCAL_LEN) return bad("the central directory comes before the first local header");

  const seen = new Set<string>();
  const records: Record[] = [];
  let declared = 0;
  let at = dirAt;
  for (let i = 0; i < count; i++) {
    if (at + CDIR_LEN > eocd || view.getUint32(at, true) !== CDIR_SIG) return bad("a central directory record is damaged");
    const flags = view.getUint16(at + 8, true);
    const method = view.getUint16(at + 10, true);
    const csize = view.getUint32(at + 20, true);
    const usize = view.getUint32(at + 24, true);
    const nameLen = view.getUint16(at + 28, true);
    const extraLen = view.getUint16(at + 30, true);
    const commentLen = view.getUint16(at + 32, true);
    const attr = view.getUint32(at + 38, true);
    const localAt = view.getUint32(at + 42, true);
    const nameAt = at + CDIR_LEN;
    if (nameAt + nameLen > eocd) return bad("a name runs past the end");
    if (usize === 0xffffffff || csize === 0xffffffff || localAt === 0xffffffff) return bad("zip64 is not accepted");
    if (flags & 1) return bad("encrypted entries are not accepted");
    if (method !== METHOD_STORED && method !== METHOD_DEFLATE) return bad("only stored or deflated entries are accepted");
    // the unix mode is in the high 16 bits of the external attributes
    if (((attr >>> 16) & S_IFMT) === S_IFLNK) return bad("links are not accepted");

    let name: string;
    try {
      name = new TextDecoder("utf-8", { fatal: true }).decode(bytes.subarray(nameAt, nameAt + nameLen));
    } catch {
      return bad("a name is not UTF-8");
    }
    if (!allowedName(name)) return bad(`${name.slice(0, 40)} is not a name a bundle holds`);
    if (seen.has(name)) return bad("a name is repeated");
    seen.add(name);
    if (i === 0 && (name !== "manifest.json" || localAt !== 0)) return bad("the manifest comes first");

    // the local header says where the data starts, with its own name and extra lengths; the data
    // must end before the central directory begins
    if (localAt + LOCAL_LEN > dirAt || view.getUint32(localAt, true) !== LOCAL_SIG) return bad("a local header is damaged");
    const dataAt = localAt + LOCAL_LEN + view.getUint16(localAt + 26, true) + view.getUint16(localAt + 28, true);
    if (dataAt + csize > dirAt) return bad("an entry's data runs into the central directory");
    records.push({ name, method, csize, usize, dataAt });

    declared += usize;
    if (declared > SUPPORT_UNPACKED_MAX) return bad("the bundle would unpack to more than 8 MiB");
    at = nameAt + nameLen + extraLen + commentLen;
  }
  if (at !== dirAt + dirSize) return bad("the central directory's records do not end where it says");

  let unpacked = 0;
  for (const r of records) {
    const data = bytes.subarray(r.dataAt, r.dataAt + r.csize);
    const made = await unpack(data, r.method, r.usize, SUPPORT_UNPACKED_MAX - unpacked);
    if (!made.ok) return bad(`${r.name}: ${made.why}`);
    unpacked += made.made;
  }
  return { ok: true, entries: count, unpacked };
}

type Unpacked = { ok: true; made: number } | { ok: false; why: string };

/**
 * How many bytes an entry unpacks to, checked against its declared size. A stored entry is its
 * bytes. A deflated one is inflated through the platform's own inflater and counted, never kept:
 * the count stops as soon as it passes the declared size or the room left under the bundle's cap,
 * so a lying size or a bomb costs at most that much work.
 */
async function unpack(data: Uint8Array, method: number, usize: number, room: number): Promise<Unpacked> {
  if (method === METHOD_STORED) {
    return data.byteLength === usize ? { ok: true, made: usize } : { ok: false, why: "its size is not what it says" };
  }
  let made = 0;
  const source = new ReadableStream<BufferSource>({
    start(controller) {
      controller.enqueue(data.slice());
      controller.close();
    },
  });
  const reader = source.pipeThrough(new DecompressionStream("deflate-raw")).getReader();
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      made += value.byteLength;
      if (made > usize) {
        reader.cancel().catch(() => {});
        return { ok: false, why: "it unpacks to more than its size says" };
      }
      if (made > room) {
        reader.cancel().catch(() => {});
        return { ok: false, why: "the bundle would unpack to more than 8 MiB" };
      }
    }
  } catch {
    return { ok: false, why: "it does not inflate" };
  }
  return made === usize ? { ok: true, made } : { ok: false, why: "its size is not what it says" };
}

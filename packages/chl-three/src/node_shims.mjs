// Zero-dependency Node.js / Bun browser API shims for Three.js GLTFExporter
// Enables exporting THREE.DataTexture procedural RGBA textures as lossless embedded PNGs inside .glb!

import { deflateSync } from "node:zlib";

// Standard PNG CRC32 table
const CRC_TABLE = new Uint32Array(256);
for (let n = 0; n < 256; n++) {
  let c = n;
  for (let k = 0; k < 8; k++) {
    c = (c & 1) ? (0xedb88320 ^ (c >>> 1)) : (c >>> 1);
  }
  CRC_TABLE[n] = c >>> 0;
}

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  }
  return (c ^ 0xffffffff) >>> 0;
}

function makePngChunk(type, data) {
  const len = data.length;
  const out = new Uint8Array(12 + len);
  const view = new DataView(out.buffer);
  view.setUint32(0, len, false);
  for (let i = 0; i < 4; i++) out[4 + i] = type.charCodeAt(i);
  out.set(data, 8);
  const crc = crc32(out.subarray(4, 8 + len));
  view.setUint32(8 + len, crc, false);
  return out;
}

export function encodeRgbaToPng(rgba, width, height, flipY = false) {
  const sig = new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]);
  const ihdr = new Uint8Array(13);
  const iv = new DataView(ihdr.buffer);
  iv.setUint32(0, width, false);
  iv.setUint32(4, height, false);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;

  const stride = width * 4;
  const raw = new Uint8Array(height * (1 + stride));
  for (let y = 0; y < height; y++) {
    const srcY = flipY ? height - 1 - y : y;
    const dstOff = y * (1 + stride);
    raw[dstOff] = 0; // Filter type 0 (None)
    raw.set(rgba.subarray(srcY * stride, (srcY + 1) * stride), dstOff + 1);
  }
  const compressed = deflateSync(raw, { level: 6 });

  const c1 = makePngChunk("IHDR", ihdr);
  const c2 = makePngChunk("IDAT", new Uint8Array(compressed.buffer, compressed.byteOffset, compressed.byteLength));
  const c3 = makePngChunk("IEND", new Uint8Array(0));

  const total = new Uint8Array(sig.length + c1.length + c2.length + c3.length);
  let off = 0;
  total.set(sig, off); off += sig.length;
  total.set(c1, off); off += c1.length;
  total.set(c2, off); off += c2.length;
  total.set(c3, off);
  return total;
}

class ShimImageData {
  constructor(data, width, height) {
    this.data = data;
    this.width = width;
    this.height = height;
  }
}

class ShimOffscreenCanvas {
  constructor(width = 1, height = 1) {
    this.width = width;
    this.height = height;
    this._rgba = null;
    this._flipY = false;
  }

  getContext() {
    const self = this;
    return {
      translate() {},
      scale(sx, sy) {
        if (sy < 0) self._flipY = true;
      },
      putImageData(imgData) {
        self.width = imgData.width;
        self.height = imgData.height;
        self._rgba = new Uint8Array(imgData.data.buffer, imgData.data.byteOffset, imgData.data.byteLength);
      },
      drawImage() {},
    };
  }

  async convertToBlob({ type = "image/png" } = {}) {
    const w = Math.max(1, this.width | 0);
    const h = Math.max(1, this.height | 0);
    const rgba = this._rgba ?? new Uint8Array(w * h * 4);
    const png = encodeRgbaToPng(rgba, w, h, this._flipY);
    return new Blob([png], { type });
  }
}

class ShimFileReader {
  constructor() {
    this.result = null;
    this.onloadend = null;
    this.onload = null;
    this.onerror = null;
  }

  readAsArrayBuffer(blob) {
    blob.arrayBuffer().then((buf) => {
      this.result = buf;
      if (this.onload) this.onload({ target: this });
      if (this.onloadend) this.onloadend({ target: this });
    }).catch((err) => {
      if (this.onerror) this.onerror(err);
    });
  }

  readAsDataURL(blob) {
    blob.arrayBuffer().then((buf) => {
      const b64 = Buffer.from(buf).toString("base64");
      this.result = `data:${blob.type || "application/octet-stream"};base64,${b64}`;
      if (this.onload) this.onload({ target: this });
      if (this.onloadend) this.onloadend({ target: this });
    }).catch((err) => {
      if (this.onerror) this.onerror(err);
    });
  }
}

export function installGltfExporterShims() {
  if (typeof globalThis.FileReader === "undefined") {
    globalThis.FileReader = ShimFileReader;
  }
  if (typeof globalThis.ImageData === "undefined") {
    globalThis.ImageData = ShimImageData;
  }
  if (typeof globalThis.OffscreenCanvas === "undefined") {
    globalThis.OffscreenCanvas = ShimOffscreenCanvas;
  }
}

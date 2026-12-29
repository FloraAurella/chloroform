// Zero-dependency Node.js / Bun browser API shims for Three.js GLTFExporter
// Enables exporting THREE.DataTexture procedural RGBA textures as lossless embedded PNGs inside .glb,
// including real pixel-accurate bilinear resampling in `drawImage()` when scaling textures!

import { deflateSync, inflateSync } from "node:zlib";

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

/**
 * Pixel-accurate bilinear resampling of RGBA buffers for `ShimOffscreenCanvas.drawImage()`.
 */
export function resampleRgba(src, sw, sh, sx0, sy0, sRectW, sRectH, dw, dh, flipY = false) {
  const out = new Uint8Array(dw * dh * 4);
  if (sw <= 0 || sh <= 0 || dw <= 0 || dh <= 0 || !src) return out;

  // Fast exact copy path when dimensions & rect match with no scaling
  if (sx0 === 0 && sy0 === 0 && sRectW === sw && sRectH === sh && dw === sw && dh === sh) {
    const stride = sw * 4;
    for (let y = 0; y < dh; y++) {
      const sy = flipY ? sh - 1 - y : y;
      out.set(src.subarray(sy * stride, (sy + 1) * stride), y * stride);
    }
    return out;
  }

  const scaleX = sRectW / dw;
  const scaleY = sRectH / dh;
  for (let y = 0; y < dh; y++) {
    const fyRaw = sy0 + (y + 0.5) * scaleY - 0.5;
    const fy = flipY ? (sy0 + sRectH - 1) - (fyRaw - sy0) : fyRaw;
    const y0 = Math.max(0, Math.min(sh - 1, Math.floor(fy)));
    const y1 = Math.max(0, Math.min(sh - 1, y0 + 1));
    const wy = Math.max(0, Math.min(1, fy - y0));

    for (let x = 0; x < dw; x++) {
      const fx = sx0 + (x + 0.5) * scaleX - 0.5;
      const x0 = Math.max(0, Math.min(sw - 1, Math.floor(fx)));
      const x1 = Math.max(0, Math.min(sw - 1, x0 + 1));
      const wx = Math.max(0, Math.min(1, fx - x0));

      const i00 = (y0 * sw + x0) * 4;
      const i10 = (y0 * sw + x1) * 4;
      const i01 = (y1 * sw + x0) * 4;
      const i11 = (y1 * sw + x1) * 4;
      const dst = (y * dw + x) * 4;

      const w00 = (1 - wx) * (1 - wy);
      const w10 = wx * (1 - wy);
      const w01 = (1 - wx) * wy;
      const w11 = wx * wy;
      for (let c = 0; c < 4; c++) {
        out[dst + c] = Math.round(
          src[i00 + c] * w00 +
          src[i10 + c] * w10 +
          src[i01 + c] * w01 +
          src[i11 + c] * w11
        );
      }
    }
  }
  return out;
}

class ShimImageData {
  constructor(data, width, height) {
    this.data = data;
    this.width = width;
    this.height = height;
  }
}

function extractImageSource(src) {
  if (!src) return null;
  if (src._rgba && src.width && src.height) {
    return { rgba: src._rgba, width: src.width | 0, height: src.height | 0, flipY: !!src._flipY };
  }
  if (src.data && src.width && src.height) {
    const bytes = new Uint8Array(src.data.buffer, src.data.byteOffset, src.data.byteLength);
    return { rgba: bytes, width: src.width | 0, height: src.height | 0, flipY: false };
  }
  return null;
}

class ShimOffscreenCanvas {
  constructor(width = 1, height = 1) {
    this.width = Math.max(1, width | 0);
    this.height = Math.max(1, height | 0);
    this._rgba = null;
    this._flipY = false;
  }

  getContext() {
    const self = this;
    return {
      translate() {},
      scale(_sx, sy) {
        if (sy < 0) self._flipY = !self._flipY;
      },
      clearRect() {
        self._rgba = new Uint8Array(self.width * self.height * 4);
      },
      putImageData(imgData) {
        const iw = imgData.width | 0;
        const ih = imgData.height | 0;
        const srcBytes = new Uint8Array(
          imgData.data.buffer,
          imgData.data.byteOffset,
          imgData.data.byteLength
        );
        if (self.width > 1 && self.height > 1 && (self.width !== iw || self.height !== ih)) {
          self._rgba = resampleRgba(srcBytes, iw, ih, 0, 0, iw, ih, self.width, self.height, false);
        } else {
          self.width = iw;
          self.height = ih;
          self._rgba = new Uint8Array(srcBytes);
        }
      },
      drawImage(src, ...args) {
        const info = extractImageSource(src);
        if (!info) return;
        let sx = 0, sy = 0, sw = info.width, sh = info.height;
        let dx = 0, dy = 0, dw = self.width, dh = self.height;
        if (args.length === 2) {
          [dx, dy] = args;
          dw = info.width;
          dh = info.height;
        } else if (args.length === 4) {
          [dx, dy, dw, dh] = args;
        } else if (args.length >= 8) {
          [sx, sy, sw, sh, dx, dy, dw, dh] = args;
        }
        dw = Math.max(1, Math.round(dw));
        dh = Math.max(1, Math.round(dh));
        const effectiveFlip = self._flipY !== info.flipY;
        const scaled = resampleRgba(
          info.rgba,
          info.width,
          info.height,
          Math.max(0, Math.round(sx)),
          Math.max(0, Math.round(sy)),
          Math.max(1, Math.round(sw)),
          Math.max(1, Math.round(sh)),
          dw,
          dh,
          effectiveFlip
        );
        // Reset flip flag since it has been baked into `_rgba`
        self._flipY = false;
        if (dx === 0 && dy === 0 && dw === self.width && dh === self.height) {
          self._rgba = scaled;
        } else {
          if (!self._rgba || self._rgba.length !== self.width * self.height * 4) {
            self._rgba = new Uint8Array(self.width * self.height * 4);
          }
          const ox = Math.round(dx);
          const oy = Math.round(dy);
          for (let y = 0; y < dh; y++) {
            const ty = oy + y;
            if (ty < 0 || ty >= self.height) continue;
            for (let x = 0; x < dw; x++) {
              const tx = ox + x;
              if (tx < 0 || tx >= self.width) continue;
              const si = (y * dw + x) * 4;
              const di = (ty * self.width + tx) * 4;
              self._rgba[di] = scaled[si];
              self._rgba[di + 1] = scaled[si + 1];
              self._rgba[di + 2] = scaled[si + 2];
              self._rgba[di + 3] = scaled[si + 3];
            }
          }
        }
      },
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

export { inflateSync };

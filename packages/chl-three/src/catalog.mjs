// M9.1/M9.4 Zero-dependency offline 3D asset catalog loader & dependency tracker (`assets/catalog.yaml`).

import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";

function parseScalar(raw) {
  const s = raw.trim();
  if (s === "" || s === "null" || s === "~") return null;
  if (s === "true") return true;
  if (s === "false") return false;
  if ((s.startsWith('"') && s.endsWith('"')) || (s.startsWith("'") && s.endsWith("'"))) {
    return s.slice(1, -1);
  }
  if (/^-?\d+(\.\d+)?$/.test(s)) return Number(s);
  return s;
}

/**
 * Lightweight deterministic YAML parser for `assets/catalog.yaml` (supports nested maps,
 * comments, strings, numbers, booleans, and simple lists — zero external npm dependencies).
 */
export function parseCatalogYaml(text) {
  const lines = text.split(/\r?\n/);
  const root = {};
  const stack = [{ indent: -1, obj: root }];

  for (let li = 0; li < lines.length; li++) {
    const rawLine = lines[li];
    const stripped = rawLine.replace(/\s+#.*$/, "");
    if (!stripped.trim() || stripped.trim().startsWith("#")) continue;

    const indent = stripped.match(/^ */)[0].length;
    const content = stripped.trim();

    while (stack.length > 1 && indent <= stack[stack.length - 1].indent) {
      stack.pop();
    }
    const parent = stack[stack.length - 1].obj;

    if (content.startsWith("- ")) {
      if (!Array.isArray(parent)) {
        throw new Error(`Unexpected list item at line ${li + 1}`);
      }
      parent.push(parseScalar(content.slice(2)));
      continue;
    }

    const colonIdx = content.indexOf(":");
    if (colonIdx === -1) continue;
    const key = content.slice(0, colonIdx).trim();
    const rest = content.slice(colonIdx + 1).trim();

    if (rest === "") {
      // Peek next non-empty line to see if child is array or object
      let nextIsList = false;
      for (let j = li + 1; j < lines.length; j++) {
        const t = lines[j].replace(/\s+#.*$/, "").trim();
        if (!t || t.startsWith("#")) continue;
        nextIsList = t.startsWith("- ");
        break;
      }
      const child = nextIsList ? [] : {};
      parent[key] = child;
      stack.push({ indent, obj: child });
    } else {
      parent[key] = parseScalar(rest);
    }
  }
  return root;
}

export function sha256File(absPath) {
  const buf = fs.readFileSync(absPath);
  return crypto.createHash("sha256").update(buf).digest("hex");
}

/** Fast header-only dimension probe for PNG, JPEG, and Radiance HDR (no full image decode needed). */
export function probeImageHeader(absPath) {
  try {
    const fd = fs.openSync(absPath, "r");
    const buf = Buffer.alloc(4096);
    const n = fs.readSync(fd, buf, 0, buf.length, 0);
    fs.closeSync(fd);
    if (n >= 24 && buf[0] === 0x89 && buf[1] === 0x50 && buf[2] === 0x4e && buf[3] === 0x47) {
      // PNG IHDR
      return { width: buf.readUInt32BE(16), height: buf.readUInt32BE(20) };
    }
    if (n >= 4 && buf[0] === 0xff && buf[1] === 0xd8) {
      // JPEG SOF marker scan
      let off = 2;
      while (off + 9 < n) {
        if (buf[off] !== 0xff) {
          off++;
          continue;
        }
        const marker = buf[off + 1];
        const segLen = buf.readUInt16BE(off + 2);
        if (
          marker === 0xc0 ||
          marker === 0xc1 ||
          marker === 0xc2 ||
          marker === 0xc3
        ) {
          return {
            height: buf.readUInt16BE(off + 5),
            width: buf.readUInt16BE(off + 7),
          };
        }
        if (segLen < 2) break;
        off += 2 + segLen;
      }
    }
    // Radiance HDR header (`-Y <h> +X <w>`)
    const head = buf.subarray(0, n).toString("latin1");
    const m = head.match(/-Y\s+(\d+)\s+\+X\s+(\d+)/);
    if (m) {
      return { width: Number(m[2]), height: Number(m[1]) };
    }
  } catch {
    // non-image or unreadable header
  }
  return { width: null, height: null };
}

/** Searches upwards from `startDir` for `assets/catalog.yaml`. */
export function discoverCatalogPath(startDir) {
  let cur = path.resolve(startDir || process.cwd());
  for (let i = 0; i < 8; i++) {
    const candidate = path.join(cur, "assets", "catalog.yaml");
    if (fs.existsSync(candidate)) return candidate;
    const parent = path.dirname(cur);
    if (parent === cur) break;
    cur = parent;
  }
  return null;
}

export function loadAssetCatalog(catalogPath) {
  const absCatalog = path.resolve(catalogPath);
  if (!fs.existsSync(absCatalog)) {
    throw new Error(`3D asset catalog not found: ${absCatalog}`);
  }
  const raw = fs.readFileSync(absCatalog, "utf8");
  const parsed = absCatalog.toLowerCase().endsWith(".json")
    ? JSON.parse(raw)
    : parseCatalogYaml(raw);
  const catalogDir = path.dirname(absCatalog);
  return {
    path: absCatalog,
    dir: catalogDir,
    version: parsed.version || 1,
    assets: parsed.assets || {},
  };
}

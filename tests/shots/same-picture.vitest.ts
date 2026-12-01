/**
 * 连拍比图（`run.mjs --repeat`）只比可视区里的图：
 * ① 逐像素一样 ⇒ 同一个画面；整块挪了 1px（视口外占位估高带小数，上面那几块落到相邻的像素行）· 边缘抗锯齿差几级 ⇒ 仍算同一个；
 * ② 多了一行字（一块颜色整片不同）· 挪了 2px · 尺寸不同 ⇒ 不同，报出对不上的像素数；
 * ③ PNG 五种行滤波（None · Sub · Up · Average · Paeth）与有无透明通道都解得对（无头 Chromium 截的图各行滤波混着用）。
 */
import { deflateSync } from "node:zlib";
import { describe, expect, it } from "vitest";
// @ts-expect-error 台架脚本是 .mjs、没有类型
import { decodePng, picturesDiffer } from "./same-picture.mjs";

type Img = { w: number; h: number; px: (x: number, y: number) => [number, number, number] };

function paeth(a: number, b: number, c: number): number {
  const p = a + b - c;
  const pa = Math.abs(p - a);
  const pb = Math.abs(p - b);
  const pc = Math.abs(p - c);
  return pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
}

/** 编一张 PNG：第 y 行用第 `y % 5` 种滤波；`alpha` ⇒ RGBA（透明通道全 255）。CRC 写 0（解码不看它）。 */
function encodePng(img: Img, alpha = false): Buffer {
  const bpp = alpha ? 4 : 3;
  const stride = img.w * bpp;
  const raw: number[][] = [];
  for (let y = 0; y < img.h; y++) {
    const row: number[] = [];
    for (let x = 0; x < img.w; x++) row.push(...img.px(x, y), ...(alpha ? [255] : []));
    raw.push(row);
  }
  const out: number[] = [];
  for (let y = 0; y < img.h; y++) {
    const f = y % 5;
    out.push(f);
    for (let i = 0; i < stride; i++) {
      const a = i >= bpp ? raw[y][i - bpp] : 0;
      const b = y > 0 ? raw[y - 1][i] : 0;
      const c = y > 0 && i >= bpp ? raw[y - 1][i - bpp] : 0;
      const pred = [0, a, b, (a + b) >> 1, paeth(a, b, c)][f];
      out.push((raw[y][i] - pred) & 0xff);
    }
  }
  const chunk = (type: string, data: Buffer): Buffer => {
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    return Buffer.concat([len, Buffer.from(type, "latin1"), data, Buffer.alloc(4)]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(img.w, 0);
  ihdr.writeUInt32BE(img.h, 4);
  ihdr[8] = 8;
  ihdr[9] = alpha ? 6 : 2;
  const sig = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  return Buffer.concat([sig, chunk("IHDR", ihdr), chunk("IDAT", deflateSync(Buffer.from(out))), chunk("IEND", Buffer.alloc(0))]);
}

/** 深底上一段横条纹（像几行字）：`dy` ＝ 条纹往下挪几像素，`noise` ＝ 条纹边缘那一列差几级，`extra` ＝ 底下多画一条。 */
function page({ dy = 0, noise = 0, extra = false, w = 40, h = 30 } = {}): Img {
  return {
    w,
    h,
    px: (x, y) => {
      const yy = y - dy;
      const stripe = yy >= 4 && yy < 20 && yy % 4 < 2 && x >= 3 && x < 35;
      if (stripe) return x === 3 ? [200 + noise, 190, 180] : [200, 190, 180];
      if (extra && y >= 24 && y < 26 && x >= 3 && x < 35) return [90, 200, 120];
      return [30 + (x % 7), 30, 34];
    },
  };
}

describe("连拍比图只比可视区里的图", () => {
  it("★ 五种行滤波 · 有无透明通道都解得对", () => {
    const img = page();
    for (const alpha of [false, true]) {
      const d = decodePng(encodePng(img, alpha));
      expect([d.width, d.height]).toEqual([img.w, img.h]);
      for (let y = 0; y < img.h; y++)
        for (let x = 0; x < img.w; x++) {
          const i = (y * img.w + x) * 3;
          expect([d.rgb[i], d.rgb[i + 1], d.rgb[i + 2]]).toEqual(img.px(x, y));
        }
    }
  });

  it("★ 一样 · 整块挪 1px · 边缘抗锯齿差几级 ⇒ 同一个画面", () => {
    const a = encodePng(page());
    expect(picturesDiffer(a, encodePng(page()))).toBe(0);
    expect(picturesDiffer(a, encodePng(page({ dy: 1 })))).toBe(0);
    expect(picturesDiffer(a, encodePng(page({ noise: 6 }), true))).toBe(0);
  });

  it("★ 多一条 · 挪 2px · 尺寸不同 ⇒ 不同", () => {
    const a = encodePng(page());
    expect(picturesDiffer(a, encodePng(page({ extra: true })))).toBeGreaterThan(0);
    expect(picturesDiffer(a, encodePng(page({ dy: 2 })))).toBeGreaterThan(0);
    expect(picturesDiffer(a, encodePng(page({ h: 31 })))).toBe(Infinity);
  });
});

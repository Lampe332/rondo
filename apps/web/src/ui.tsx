// Small shared pieces: icons, avatars, the brand mark.

import { useId, useState, type CSSProperties } from "react";
import { avatarUrl, personaAvatarUrl, thumbUrl } from "./api";

const PATHS = {
  users:
    "M16 19v-1.5a3.5 3.5 0 0 0-3.5-3.5h-5A3.5 3.5 0 0 0 4 17.5V19M10 10.5a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM20 19v-1.5a3.5 3.5 0 0 0-2.5-3.35M15 4.65a3 3 0 0 1 0 5.7",
  plus: "M12 5v14M5 12h14",
  send: "M12 19V5M6 11l6-6 6 6",
  stop: "M7.5 7.5h9v9h-9z",
  speaker: "M4 9.5v5h3.5l5 4v-13l-5 4H4ZM16 9a4.2 4.2 0 0 1 0 6M18.6 6.4a8 8 0 0 1 0 11.2",
  pause: "M9 6.5v11M15 6.5v11",
  play: "M8.5 6v12l9.5-6-9.5-6Z",
  back: "M15 5l-7 7 7 7",
  trash: "M4.5 7h15M10 7V4.5h4V7M6.5 7l.8 12h9.4l.8-12M10 10.5v5M14 10.5v5",
  search: "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14ZM20 20l-4-4",
  close: "M6 6l12 12M18 6L6 18",
  upload: "M12 15V4M7.5 8.5 12 4l4.5 4.5M5 15v3.5h14V15",
  chat: "M5 6.5h14v9.5H11l-4 3.5V16H5z",
  sliders: "M5 8h6M15 8h4M5 16h3M12 16h7M13 5.5v5M10 13.5v5",
  home: "M4.5 11 12 4.5l7.5 6.5M6.5 9.5V19h11V9.5M10 19v-5h4v5",
  pencil: "M5 19h3.5L18.5 9 15 5.5 5 15.5zM13.5 7l3.5 3.5",
  copy: "M9 9h10.5v10.5H9zM5 15V4.5h10.5",
  check: "M5 12.5l4.5 4.5L19 7.5",
  rewind: "M4 4.5v5h5M4 9.5l2.6-2.6A8 8 0 1 1 4.6 15",
  fork: "M7 8a2 2 0 1 0 0-4 2 2 0 0 0 0 4ZM17 8a2 2 0 1 0 0-4 2 2 0 0 0 0 4ZM12 20a2 2 0 1 0 0-4 2 2 0 0 0 0 4ZM7 8v1.5A2.5 2.5 0 0 0 9.5 12h5A2.5 2.5 0 0 0 17 9.5V8M12 12v4",
  gear: "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM10.3 3.5h3.4l.5 2.3 1.6.9 2.2-.8 1.7 2.9-1.7 1.6v1.9l1.7 1.6-1.7 2.9-2.2-.8-1.6.9-.5 2.3h-3.4l-.5-2.3-1.6-.9-2.2.8-1.7-2.9 1.7-1.6v-1.9L4.3 8.8 6 5.9l2.2.8 1.6-.9z",
  list: "M9 6.5h10M9 12h10M9 17.5h10M5 6.5h.01M5 12h.01M5 17.5h.01",
  more: "M5.2 12a.8.8 0 1 0 1.6 0 .8.8 0 1 0-1.6 0ZM11.2 12a.8.8 0 1 0 1.6 0 .8.8 0 1 0-1.6 0ZM17.2 12a.8.8 0 1 0 1.6 0 .8.8 0 1 0-1.6 0Z",
  select: "M5 5h14v14H5zM8.5 12.2l2.4 2.4 4.6-5.1",
  star: "M12 4.2l2.4 4.9 5.4.8-3.9 3.8.9 5.4L12 16.6l-4.8 2.5.9-5.4-3.9-3.8 5.4-.8z",
  tag: "M4.5 4.5h7l8 8-7 7-8-8zM8.5 8.5h.01",
  download: "M12 4v11M7.5 10.5 12 15l4.5-4.5M5 19.5h14",
  down: "M12 5v14M6 13l6 6 6-6",
  next: "M5 12h14M13 6l6 6-6 6",
  card: "M6.5 4.5h11a1.5 1.5 0 0 1 1.5 1.5v12a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 5 18V6a1.5 1.5 0 0 1 1.5-1.5ZM8.5 9h7M8.5 12.5h7M8.5 16h4",
  // Places that come later ("Bald") and the quick actions.
  book: "M5 5.5A1.5 1.5 0 0 1 6.5 4H12v15.5H6.5A1.5 1.5 0 0 1 5 18zM12 4h5.5A1.5 1.5 0 0 1 19 5.5V18a1.5 1.5 0 0 1-1.5 1.5H12M7.5 8h2M14.5 8h2",
  persona: "M4.5 6h15v12h-15zM9 13a2 2 0 1 0 0-4 2 2 0 0 0 0 4ZM6.5 15.5a2.8 2.8 0 0 1 5 0M14 10h3M14 13h3",
  voice: "M4 9.5v5h3.5l4.5 4v-13l-4.5 4zM15.5 9.2a4 4 0 0 1 0 5.6M18 6.7a7.5 7.5 0 0 1 0 10.6",
  mute: "M4 9.5v5h3.5l4.5 4v-13l-4.5 4zM16 9.5l5 5M21 9.5l-5 5",
  group: "M3.5 5.5h11v8H8.5l-3 2.5v-2.5h-2zM14.5 9h6v8h-2v2.5l-3-2.5H10v-3.5",
  model: "M7 7h10v10H7zM10 10h4v4h-4zM10 3.5V7M14 3.5V7M10 17v3.5M14 17v3.5M3.5 10H7M3.5 14H7M17 10h3.5M17 14h3.5",
  chart: "M4.5 19.5h15M7 16v-5M12 16V6M17 16v-8",
  qr: "M4.5 4.5h6v6h-6zM13.5 4.5h6v6h-6zM4.5 13.5h6v6h-6zM13.5 13.5h2.5V16h-2.5zM17 17h2.5v2.5H17zM7.5 7.5h.01M16.5 7.5h.01M7.5 16.5h.01",
  idea: "M12 4a5.5 5.5 0 0 0-3.3 9.9c.5.4.8 1 .8 1.6v2h5v-2c0-.6.3-1.2.8-1.6A5.5 5.5 0 0 0 12 4ZM10.5 20h3",
  memory: "M19.5 12A7.5 7.5 0 1 1 17 6.4M12 8v4l2.5 2.5M19.5 4v3.5H16",
  palette:
    "M12 4.5a7.5 7.5 0 1 0 0 15c.9 0 1.5-.6 1.5-1.4 0-.4-.2-.8-.4-1.1-.2-.3-.4-.7-.4-1.1 0-.8.7-1.4 1.5-1.4H16a3.5 3.5 0 0 0 3.5-3.5c0-3.7-3.4-6.5-7.5-6.5ZM8 12h.01M10 8.5h.01M14.5 8.5h.01",
  chevron: "M7 10l5 5 5-5",
  bolt: "M13 3.5 5.5 13.5H12l-1 7 7.5-10H12z",
  layout: "M4.5 4.5h15v15h-15zM4.5 10h15M10 10v9.5",
  updown: "M8 9.5l4-4 4 4M8 14.5l4 4 4-4",
  pin: "M9 4.5h6M10 4.5v5L7 13v1.5h10V13l-3-3.5v-5M12 14.5V20",
  follow: "M4.5 12h11M11.5 7.5 16 12l-4.5 4.5M19.5 5v14",
  overlap: "M9.5 17a5 5 0 1 0 0-10 5 5 0 0 0 0 10ZM14.5 17a5 5 0 1 0 0-10 5 5 0 0 0 0 10Z",
  alert: "M12 4.5 20.5 19.5h-17zM12 10v4M12 16.8h.01",
  link: "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1",
  folder: "M4.5 7V18a1.5 1.5 0 0 0 1.5 1.5h12a1.5 1.5 0 0 0 1.5-1.5V9.5A1.5 1.5 0 0 0 18 8h-6.5L9.5 5.5H6A1.5 1.5 0 0 0 4.5 7Z",
  refresh: "M5 11a7 7 0 0 1 12.5-3.5l2 2M19.5 5v4.5H15M19 13a7 7 0 0 1-12.5 3.5l-2-2M4.5 19v-4.5H9",
  goon: "M5 7h14M5 12h9M5 17h4M13 17h7M17 14l3 3-3 3",
  picture: "M4.5 5.5h15v13h-15zM4.5 15.5l4.5-4.5 4 4 2.5-2.5 4 4M15 9.5h.01",
} as const;

export type IconName = keyof typeof PATHS;

export function Icon({ name, small }: { name: IconName; small?: boolean }) {
  return (
    <svg className={small ? "ic sm" : "ic"} viewBox="0 0 24 24" aria-hidden="true">
      <path d={PATHS[name]} />
    </svg>
  );
}

// The ring of design/icon/rondo-32.svg (1024 units), drawn in one stroke whose end passes its beginning.
const MARK_RING =
  "M402.8 337.3C406.9 336.1 419.1 332.1 427.2 330.2C435.4 328.3 443.5 326.9 451.6 326.0" +
  "C459.7 325.2 467.8 324.9 475.8 325.2C483.8 325.5 491.7 326.5 499.4 327.9C507.0 329.4 514.6 331.5 521.8 334.0" +
  "C529.0 336.5 536.0 339.6 542.6 342.8C549.2 346.1 555.5 349.8 561.5 353.4C567.6 357.0 573.3 360.5 578.8 364.4" +
  "C584.3 368.3 589.6 372.3 594.5 376.6C599.5 380.9 604.1 385.5 608.4 390.1C612.8 394.8 616.8 399.6 620.7 404.5" +
  "C624.5 409.4 628.1 414.4 631.5 419.4C634.9 424.4 638.1 429.5 641.3 434.6C644.4 439.7 647.3 444.9 650.2 450.1" +
  "C653.1 455.3 655.9 460.6 658.6 466.0C661.3 471.4 663.9 476.9 666.5 482.5C669.0 488.2 671.5 494.0 673.8 500.0" +
  "C676.1 506.1 678.3 512.3 680.3 518.8C682.3 525.2 684.2 532.0 685.6 538.9C687.1 545.9 688.4 553.1 689.2 560.5" +
  "C690.1 568.0 690.6 575.7 690.5 583.5C690.5 591.3 690.0 599.4 688.9 607.4C687.8 615.5 686.1 623.8 683.8 631.9" +
  "C681.4 640.0 678.5 648.2 674.9 656.1C671.2 664.0 666.9 671.9 661.9 679.3C656.9 686.7 651.3 693.9 645.0 700.5" +
  "C638.8 707.1 631.8 713.4 624.4 719.0C617.0 724.5 609.0 729.6 600.7 733.9C592.3 738.2 583.4 741.8 574.4 744.7" +
  "C565.4 747.6 555.9 749.7 546.5 751.0C537.1 752.4 527.4 752.9 517.9 752.7C508.3 752.6 498.7 751.6 489.3 749.9" +
  "C479.9 748.3 470.6 745.8 461.6 742.9C452.6 739.9 443.8 736.2 435.4 732.1C426.9 728.0 418.8 723.3 411.1 718.2" +
  "C403.3 713.1 395.9 707.6 388.9 701.8C381.9 695.9 375.3 689.7 369.0 683.4C362.7 677.0 356.8 670.3 351.2 663.5" +
  "C345.6 656.7 340.3 649.7 335.3 642.6C330.3 635.4 325.6 628.1 321.1 620.7C316.6 613.3 312.4 605.7 308.4 598.0" +
  "C304.4 590.2 300.6 582.4 297.1 574.3C293.5 566.2 290.2 558.0 287.1 549.5C284.1 541.0 281.2 532.3 278.8 523.4" +
  "C276.3 514.5 274.1 505.3 272.3 495.9C270.6 486.5 269.2 476.8 268.3 466.9C267.4 457.0 267.0 446.9 267.2 436.6" +
  "C267.4 426.4 268.1 415.8 269.6 405.3C271.1 394.9 273.2 384.2 276.1 373.6C279.0 363.1 282.7 352.5 287.1 342.2" +
  "C291.6 331.9 296.8 321.6 302.8 311.9C308.8 302.1 315.7 292.6 323.3 283.6C330.8 274.6 339.1 266.1 347.9 258.0" +
  "C356.7 249.8 366.0 242.0 375.9 234.8C385.7 227.6 396.2 220.9 407.1 214.8C417.9 208.6 429.3 203.1 441.0 198.0" +
  "C452.8 193.0 464.9 188.5 477.4 184.5C489.9 180.4 502.7 176.9 515.9 173.8C529.1 170.8 542.6 168.1 556.6 165.9" +
  "C570.5 163.7 592.4 161.6 599.6 160.8L599.6 160.8C592.6 158.1 572.2 149.0 557.9 145.0" +
  "C543.7 141.0 528.8 138.2 513.9 136.6C499.1 135.0 483.9 134.7 468.9 135.4C453.9 136.2 438.8 138.1 424.0 141.0" +
  "C409.2 143.9 394.5 147.8 380.1 152.6C365.8 157.4 351.6 163.2 337.9 169.7C324.2 176.2 310.8 183.6 297.9 191.8" +
  "C285.1 199.9 272.8 209.0 260.9 218.6C249.0 228.3 237.6 238.6 226.7 249.4C215.8 260.3 205.3 271.7 195.5 283.7" +
  "C185.7 295.7 176.4 308.2 167.9 321.3C159.4 334.4 151.5 348.1 144.5 362.3C137.5 376.4 131.2 391.1 125.9 406.1" +
  "C120.7 421.1 116.3 436.6 113.0 452.2C109.7 467.9 107.4 483.9 106.3 499.9C105.1 515.9 105.1 532.2 106.2 548.3" +
  "C107.3 564.3 109.6 580.4 113.0 596.1C116.4 611.8 121.1 627.4 126.7 642.4C132.4 657.4 139.2 672.1 147.0 685.9" +
  "C154.8 699.8 163.7 713.2 173.3 725.7C183.0 738.2 193.7 750.0 204.9 760.8C216.1 771.6 228.3 781.6 240.8 790.5" +
  "C253.3 799.5 266.5 807.5 279.9 814.5C293.3 821.5 307.2 827.5 321.1 832.6C335.0 837.7 349.3 841.7 363.5 844.9" +
  "C377.6 848.1 391.9 850.2 406.0 851.7C420.1 853.1 434.2 853.6 448.1 853.4C461.9 853.2 475.6 852.2 489.0 850.7" +
  "C502.4 849.1 515.6 846.8 528.5 844.0C541.4 841.2 554.0 837.8 566.3 834.0C578.7 830.1 590.7 825.7 602.5 820.9" +
  "C614.3 816.1 625.8 810.8 637.0 805.1C648.3 799.5 659.2 793.3 669.9 786.8C680.6 780.2 691.0 773.3 701.1 765.8" +
  "C711.3 758.4 721.1 750.5 730.6 742.2C740.0 733.9 749.2 725.1 757.9 715.8C766.6 706.5 775.0 696.8 782.8 686.6" +
  "C790.6 676.3 798.0 665.6 804.7 654.4C811.4 643.3 817.6 631.6 822.9 619.6C828.3 607.6 833.0 595.2 836.8 582.5" +
  "C840.7 569.8 843.7 556.7 845.8 543.5C847.9 530.3 849.1 516.8 849.3 503.5C849.5 490.1 848.7 476.5 846.9 463.3" +
  "C845.1 450.0 842.3 436.7 838.6 423.9C834.8 411.1 830.0 398.4 824.4 386.4C818.8 374.4 812.1 362.7 804.7 351.8" +
  "C797.4 340.9 789.0 330.5 780.2 321.0C771.3 311.4 761.7 302.6 751.6 294.6C741.6 286.6 730.8 279.5 719.9 273.2" +
  "C709.0 266.9 697.6 261.5 686.1 256.9C674.7 252.3 662.9 248.6 651.2 245.7C639.5 242.8 627.7 240.7 616.1 239.4" +
  "C604.4 238.2 592.7 237.7 581.3 238.3C569.9 238.9 558.5 240.6 547.7 243.0C536.8 245.3 526.3 248.6 516.2 252.2" +
  "C506.2 255.9 496.5 260.2 487.4 264.9C478.3 269.5 469.6 274.7 461.5 280.1C453.4 285.5 445.7 291.3 438.6 297.3" +
  "C431.5 303.4 424.9 309.8 418.9 316.4C412.9 323.1 405.5 333.8 402.8 337.3Z";

/** Rondo's mark, the app icon's drawing for small sizes: a ring on a tile. Its four colours follow the
 *  colour theme (tokens --mark-* in style.css); the Smaragd theme has the icon's own green. */
export function BrandMark({ className }: { className: string }) {
  const id = useId();
  return (
    <svg className={className} viewBox="0 0 1024 1024" aria-hidden="true">
      <defs>
        <linearGradient id={`${id}t`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" style={{ stopColor: "var(--mark-tile-top)" }} />
          <stop offset="1" style={{ stopColor: "var(--mark-tile-bottom)" }} />
        </linearGradient>
        <linearGradient id={`${id}r`} gradientUnits="userSpaceOnUse" x1="300" y1="180" x2="740" y2="850">
          <stop offset="0" style={{ stopColor: "var(--mark-ring-light)" }} />
          <stop offset="1" style={{ stopColor: "var(--mark-ring-dark)" }} />
        </linearGradient>
      </defs>
      <rect width="1024" height="1024" rx="232" fill={`url(#${id}t)`} />
      <path transform="translate(40 8)" d={MARK_RING} fill={`url(#${id}r)`} />
    </svg>
  );
}

/** The card's (or persona's) own picture, or the initial on a flat tone when there is none. */
// A character without a picture keeps one colour of its own, so it is recognised at a glance.
// The hues sit at least 30 degrees apart and leave out violet.
const HUES = [14, 38, 68, 128, 162, 192, 214, 332, 352];
export const hueOf = (name: string) => {
  let h = 0;
  for (const ch of name) h = (h * 31 + ch.codePointAt(0)!) >>> 0;
  return HUES[h % HUES.length];
};

/** The character's own hue as a CSS variable; the stylesheet derives its ink, tint and field from it. */
export const hueStyle = (name: string) => ({ "--h": hueOf(name) }) as CSSProperties;

type PortraitProps = {
  /** Anything that carries a character's picture: a library entry, a recent chat. */
  who: { id: number; name: string; has_avatar: boolean; avatar_rev: number; avatar_pos: [number, number] };
  className: string;
  /** A picture picked but not saved yet (object URL); shown instead of the stored one. */
  preview?: string;
  /** A crop position chosen but not saved yet. */
  pos?: [number, number];
  /** Whose picture: a character's (default) or a persona's. */
  kind?: "character" | "persona";
  /** A character's original picture instead of its small thumbnail (the editor, the character's own page). */
  full?: boolean;
};

export function Portrait({ who, className, preview, pos, kind = "character", full }: PortraitProps) {
  const [x, y] = pos ?? who.avatar_pos;
  // Grids and lists take the thumbnail (same aspect, so the crop position fits it too).
  const url = kind === "persona" ? personaAvatarUrl : full ? avatarUrl : thumbUrl;
  const src = preview ?? (who.has_avatar ? url(who.id, who.avatar_rev) : null);
  const [broken, setBroken] = useState<string | null>(null);
  const name = who.name;
  if (src && broken !== src) {
    return (
      <img
        className={className}
        src={src}
        alt=""
        loading="lazy"
        decoding="async"
        draggable={false}
        style={{ objectPosition: `${x}% ${y}%` }}
        onError={() => setBroken(src)}
      />
    );
  }
  return (
    <span className={`${className} initial`} style={hueStyle(name)} aria-hidden="true">
      {(name.trim()[0] ?? "?").toUpperCase()}
    </span>
  );
}

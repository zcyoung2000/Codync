import { Image } from "nsh";

const paths = {
  chat: '<path d="M21 15a4 4 0 0 1-4 4H7l-4 3V7a4 4 0 0 1 4-4h10a4 4 0 0 1 4 4z"/>',
  threads: '<path d="M6 3v12a3 3 0 0 0 3 3h9M6 7h12"/><circle cx="6" cy="3" r="2"/><circle cx="20" cy="7" r="2"/><circle cx="20" cy="18" r="2"/>',
  workflow: '<rect x="3" y="3" width="6" height="6" rx="1"/><rect x="15" y="15" width="6" height="6" rx="1"/><path d="M6 9v9h9M9 6h9v9"/>',
  computer: '<rect x="2" y="3" width="20" height="14" rx="2"/><path d="M8 21h8m-4-4v4"/>',
  network: '<rect x="9" y="2" width="6" height="6" rx="1"/><rect x="2" y="16" width="6" height="6" rx="1"/><rect x="16" y="16" width="6" height="6" rx="1"/><path d="M12 8v4M5 16v-4h14v4"/>',
  extension: '<path d="M8 3h3a3 3 0 1 1 6 0h3v6a3 3 0 1 0 0 6v6h-6a3 3 0 1 0-6 0H3v-6a3 3 0 1 0 0-6V3z"/>',
  usage: '<path d="M4 20V10m8 10V4m8 16v-7"/>',
  settings: '<path d="m9 3 1 3h4l1-3 3 2-1 3 2 3 3 1v3l-3 1-2 3 1 3-3 1-1-3h-4l-1 3-3-2 1-3-2-3-3-1v-3l3-1 2-3-1-3z"/><circle cx="12" cy="13" r="3"/>',
  memory: '<path d="M12 4a4 4 0 0 0-7 3 4 4 0 0 0-2 7 4 4 0 0 0 5 6 4 4 0 0 0 4-2V4zm0 0a4 4 0 0 1 7 3 4 4 0 0 1 2 7 4 4 0 0 1-5 6 4 4 0 0 1-4-2"/>',
  library: '<path d="M4 3v18m5-18v18m5-18 5 18"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
  search: '<circle cx="10" cy="10" r="7"/><path d="m15 15 6 6"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  send: '<path d="m22 2-7 20-4-9-9-4 20-7zM22 2 11 13"/>',
  stop: '<rect x="6" y="6" width="12" height="12" rx="1"/>',
  more: '<circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>',
  sidebar: '<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M9 3v18"/>',
  attach: '<path d="m21 11-9 9a6 6 0 0 1-8-8L14 2a4 4 0 0 1 6 6L10 18a2 2 0 0 1-3-3l9-9"/>',
  user: '<circle cx="12" cy="8" r="4"/><path d="M4 22v-3a8 8 0 0 1 16 0v3"/>',
  refresh: '<path d="M21 7v5h-5M3 17v-5h5M5 6a8 8 0 0 1 14 0l2 6M3 12l2 6a8 8 0 0 0 14 0"/>',
  close: '<path d="m6 6 12 12M6 18 18 6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  edit: '<path d="m16 3 5 5-13 13H3v-5zM14 5l5 5"/>',
  folder: '<path d="M3 7V4h7l2 3h9v13H3z"/>',
  copy: '<rect x="8" y="8" width="13" height="13" rx="2"/><path d="M16 8V3H3v13h5"/>',
  reply: '<path d="m9 4-7 7 7 7v-5h4a7 7 0 0 1 8 7v-6a7 7 0 0 0-8-7H9z"/>',
  check: '<path d="m5 12 4 4L19 6"/>',
} as const;

export type IconName = keyof typeof paths;

export function Icon(props: { name: IconName; size?: "sm" | "md" }) {
  return <Image
    src={`data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">${paths[props.name]}</svg>`)}`}
    class={`${props.size === "md" ? "size-5" : "size-4"} tint-foreground`}
    accessibilityElementsHidden
  />;
}

import type { JsonObject } from "../contracts";

export const BOT_AVATAR_COLORS = [
  { value: "black", title: "黑色", hex: "#2B2B2B" },
  { value: "brown", title: "棕色", hex: "#936439" },
  { value: "red", title: "红色", hex: "#FF263C" },
  { value: "orange", title: "橙色", hex: "#FF6700" },
  { value: "yellow", title: "黄色", hex: "#FF9800" },
  { value: "green", title: "绿色", hex: "#00C972" },
  { value: "cyan", title: "青色", hex: "#00BCA6" },
  { value: "blue", title: "蓝色", hex: "#1084FE" },
  { value: "violet", title: "紫色", hex: "#9159FE" },
  { value: "magenta", title: "洋红色", hex: "#FF309B" },
  { value: "gray", title: "灰色", hex: "#777777" },
];

export const BOT_AVATAR_SHAPES = ["blob", "pebble", "squircle", "tablet", "wedge", "hex", "cloud", "teardrop"];

export function newBotAvatar(random: () => number = Math.random): JsonObject {
  const colorIndex = Math.min(BOT_AVATAR_COLORS.length - 1, Math.floor(random() * BOT_AVATAR_COLORS.length));
  const shapeIndex = Math.min(BOT_AVATAR_SHAPES.length - 1, Math.floor(random() * BOT_AVATAR_SHAPES.length));
  return { avatarColor: BOT_AVATAR_COLORS[colorIndex].value, avatarShape: BOT_AVATAR_SHAPES[shapeIndex] };
}

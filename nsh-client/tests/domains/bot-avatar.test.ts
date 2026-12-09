import { expect, test } from "nsh/test";
import { BOT_AVATAR_COLORS, BOT_AVATAR_SHAPES, newBotAvatar } from "../../src/features/bots/avatar";

test("Bot avatar choices match the official color palette and shape identifiers", () => {
  expect(BOT_AVATAR_COLORS.map(color => color.value)).toEqual(["black", "brown", "red", "orange", "yellow", "green", "cyan", "blue", "violet", "magenta", "gray"]);
  expect(BOT_AVATAR_SHAPES).toEqual(["blob", "pebble", "squircle", "tablet", "wedge", "hex", "cloud", "teardrop"]);
});

test("New Bot avatars choose valid independent palette entries", () => {
  expect(newBotAvatar(() => 0)).toEqual({ avatarColor: "black", avatarShape: "blob" });
  expect(newBotAvatar(() => 0.999)).toEqual({ avatarColor: "gray", avatarShape: "teardrop" });
});

import { mount } from "nsh";
import { SettingsFixture } from "./SettingsHarness";

mount(() => <SettingsFixture mode="write-error" />);

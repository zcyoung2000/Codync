import { cleanup, View } from "nsh";
import { Window } from "nsh/desktop";
import { createPreferences } from "../../src/app/preferences";
import { createStore } from "../../src/app/store";
import type { LoginItemSettings } from "../../src/features/settings/SettingsPage";
import { SettingsPage } from "../../src/features/settings/SettingsPage";
import { FixtureSession } from "../shell/FixtureSession";

export type SettingsMode = "loading" | "read-error" | "write-error";

export function SettingsFixture(props: { mode: SettingsMode }) {
  const native = new FixtureSession();
  const store = createStore(native);
  const preferences = createPreferences();
  let reads = 0;
  const loginItemSettings: LoginItemSettings = {
    read: () => {
      reads++;
      if (props.mode === "loading") return new Promise(() => {});
      if (props.mode === "read-error" && reads === 1) return Promise.reject(new Error("隔离读取被拒绝"));
      return Promise.resolve(props.mode === "write-error");
    },
    write: async () => {
      if (props.mode === "write-error") throw new Error("隔离写入被拒绝");
    },
  };
  cleanup(() => { store.close(); preferences.close(); });
  return <Window id="main" title="Codync Settings Fixture" defaultSize={{ width: 1200, height: 800 }}>
    <View class="flex-1"><SettingsPage store={store} preferences={preferences} loginItemSettings={loginItemSettings} /></View>
  </Window>;
}

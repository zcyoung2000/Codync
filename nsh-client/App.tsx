import { cleanup, effect, mount, untracked } from "nsh";
import { Application, Window } from "nsh/desktop";
import { Session } from "codync-native";
import { MainWindow } from "./src/app/MainWindow";
import { ActivityWindow } from "./src/app/ActivityWindow";
import { createStore } from "./src/app/store";
import { createConversation } from "./src/app/conversation";
import { createPreferences } from "./src/app/preferences";
import { installDesktop } from "./src/app/desktop";
import { persistDrafts } from "./src/app/drafts";
import { installLibraryComposer } from "./src/app/library";
import { ChatPage } from "./src/features/chat/ChatPage";
import { LibraryPage } from "./src/features/library/LibraryPage";
import { receiveLibraryReadState } from "./src/features/library/read-state";
import { invalidateLibraryReads } from "./src/features/library/ports";
import { ComposerDictation } from "./src/features/voice/ComposerDictation";
import { ReadAloudButton } from "./src/features/voice/ReadAloudButton";
import { createRemoteAppRuntime } from "./src/app/remote";

function DesktopApp() {
  const native = new Session();
  const store = createStore(native);
  const preferences = createPreferences();
  const remote = createRemoteAppRuntime();
  const remoteQuit = Application.on("quit", () => remote.close());
  const conversation = createConversation(store);
  persistDrafts(store.chatSession, store.notify, () => conversation.acknowledgeSavedDrafts?.("chat"));
  installLibraryComposer(store.feature, conversation);
  let updates = "";
  installDesktop(store, preferences);
  effect(() => {
    const state = store.state();
    const contextKey = store.identity();
    const ready = store.online();
    const generation = store.generation();
    const mainChat = store.snapshot().selectedThread == null;
    untracked(() => receiveLibraryReadState(store.feature, ready ? {
      sessionId: String(state.sessionId), generation, contextKey, mainChat,
      readArtifact: "whole-v1", readUpload: "whole-v1", readFile: "library-entry-chunks-v1",
    } : null));
  });
  effect(() => {
    const next = JSON.stringify(store.snapshot().libraryUpdates ?? null);
    untracked(() => {
      if (updates && next !== updates) invalidateLibraryReads(store.feature, "Library 内容已变化；请读取当前版本。");
      updates = next;
    });
  });
  cleanup(() => { remoteQuit(); remote.close(); receiveLibraryReadState(store.feature, null); store.close(); preferences.close(); native.dispose(); });
  return <>
    <Window id="main" title="Codync" defaultSize={{ width: 1200, height: 800 }} minSize={{ width: 800, height: 560 }} titleBar={{ style: "hidden", height: 56, controlsOffset: { x: 12, y: 22 } }}>
      <MainWindow store={store} preferences={preferences}
        chat={() => <ChatPage client={store.feature} conversation={conversation} composerAccessory={context => <ComposerDictation context={context} />} />}
        library={() => <LibraryPage client={store.feature} />}
        remote={remote}
        speech={() => <ReadAloudButton store={store} />} />
    </Window>
    <ActivityWindow store={store} preferences={preferences} />
  </>;
}

mount(DesktopApp);

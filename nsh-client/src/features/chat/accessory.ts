import type { ChatTarget, ComposerAccessoryContext, Conversation, DraftInsertion } from "./contracts";
import { sameTarget } from "./session";

interface AccessoryControls {
  session(): Conversation["session"];
  active(): boolean;
  busy(): boolean;
  report(reason: unknown): void;
}

export function createComposerAccessory(port: Conversation, target: ChatTarget, controls: AccessoryControls): ComposerAccessoryContext {
  const owner = { ...target };
  const busy = () => {
    const session = controls.session();
    const state = session.sendState(owner);
    return state.pending || state.reviewing || session.staging(owner) || controls.busy();
  };
  const disabled = () => !controls.active() || busy() || !controls.session().canInsert(port, owner);
  const write = (ticket: DraftInsertion, text: string, append: boolean): boolean => {
    if (disabled() || !sameTarget(ticket.target, owner)) return false;
    try {
      return append ? controls.session().appendInsertion(port, ticket, text) : controls.session().setInsertion(port, ticket, text);
    } catch (reason) {
      controls.report(reason);
      return false;
    }
  };
  return {
    target: { ...owner },
    getDraft: () => {
      const draft = controls.session().draft(owner);
      return { target: { ...owner }, text: draft.text, revision: draft.version };
    },
    busy,
    readOnly: () => port.activity().talk === false,
    unknown: () => controls.session().sendState(owner).unknown,
    disabled,
    capture: () => disabled() ? null : controls.session().captureInsertion(port, owner),
    set: (ticket, text) => write(ticket, text, false),
    append: (ticket, text) => write(ticket, text, true),
  };
}

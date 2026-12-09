import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { type FeatureClient, type Json, type JsonObject, type MutationResult } from "../../src/features/contracts";
import { RoutinesPage } from "../../src/features/routines/RoutinesPage";

function RoutineRecoveryFixture() {
  const request = signal<JsonObject>({});
  let scheduleFailures = 2;
  const client: FeatureClient = {
    online: () => true, botId: () => "fixture-bot", botConfig: () => ({ id: "fixture-bot", kind: "agent" }), notify: () => {},
    async read(method): Promise<Json> {
      if (method === "routines") return { routines: [], runs: [], followUps: [] };
      if (method === "routineSchedule") {
        if (scheduleFailures > 0) { scheduleFailures--; throw new Error("fixture：首次排程读取失败"); }
        return { draft: { kind: "cron", calendarStyle: "daily", hour: 17, minute: 0, zone: "UTC", original: [] }, triggers: [{ type: "cron", expression: "0 17 * * *", timeZone: "UTC" }], summary: "隔离 fixture 排程预览" };
      }
      throw new Error(`fixture 未提供 ${method}`);
    },
    async mutate(method, body): Promise<MutationResult> {
      request.set({ method, body });
      return { id: "fixture-api", outcome: "succeeded", message: "saved", value: { routine: body } };
    },
  };
  return <View class="flex-1 bg-background"><RoutinesPage client={client} /><Text testID="recovery-request">request:{JSON.stringify(request())}</Text></View>;
}

mount(() => <Window id="main" title="Routine recovery fixture" defaultSize={{ width: 1200, height: 800 }}><RoutineRecoveryFixture /></Window>);

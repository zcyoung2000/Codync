import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Bridge } from "codync-native";
import { Button } from "../src/ui/Button";

function BridgeFixture() {
  const result = signal("");
  return <View class="flex-1 items-center justify-center gap-4 bg-background">
    <Text class="text-base font-semibold text-foreground">{Bridge.version()}</Text>
    <Button label="验证原生模块" onPress={() => result.set(Bridge.digest("abc"))} />
    <Text testID="native-result" class="text-sm text-foreground">{result()}</Text>
  </View>;
}

mount(() => <Window id="bridge-fixture"><BridgeFixture /></Window>);

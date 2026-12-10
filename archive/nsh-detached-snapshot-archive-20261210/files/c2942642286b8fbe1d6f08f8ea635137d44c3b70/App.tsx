import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Bridge } from "codync-native";
import { Button } from "./src/ui/Button";

function App() {
  const result = signal("");
  return <View class="flex-1 items-center justify-center gap-4 bg-background">
    <Text class="text-lg font-semibold text-foreground">Codync</Text>
    <Text class="text-sm text-muted-foreground">{Bridge.version()}</Text>
    <Button label="验证原生模块" onPress={() => result.set(Bridge.digest("abc"))} />
    <Text testID="native-result" class="text-sm text-foreground">{result()}</Text>
  </View>;
}

mount(() => <Window id="main"><App /></Window>);

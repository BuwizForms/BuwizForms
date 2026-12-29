// Asked once on each device, on a page of its own at Home, and only where the account's server offers it: whether the account keeps the
// returns, so that all devices have them. Nothing of a return leaves the device before Yes.
import { signal, View } from "nsh";
import { errorText } from "../../lib/errors";
import { store } from "../../shell/store";
import { Text } from "../../ui";
import { OpenPage, PageButton, PageHeading, SoftLine } from "../auth/parts";
import { QUESTION_LINES, QUESTION_TITLE } from "./online";

export function ReturnsQuestion() {
  const busy = signal(false);
  const failed = signal("");
  const yes = async () => {
    if (busy()) return;
    busy.set(true);
    failed.set("");
    try {
      await store.writeAsync("keep_returns_online", true, false);
    } catch (error) {
      failed.set(errorText(error));
    }
    busy.set(false);
  };
  const notNow = () => {
    try {
      store.write("returns_online_not_now");
    } catch (error) {
      failed.set(errorText(error));
    }
  };
  return (
    <OpenPage testID="returns-question">
      <PageHeading testID="returns-question-title">{QUESTION_TITLE}</PageHeading>
      <View class="w-full gap-2">
        {QUESTION_LINES.map((line) => (
          <SoftLine size={15}>{line}</SoftLine>
        ))}
      </View>
      <If when={failed()}>
        <Text testID="returns-question-failed" variant="meta" tone="danger">{failed()}</Text>
      </If>
      <View class="w-full gap-2.5">
        <PageButton testID="returns-question-yes" label="Yes, keep them" busy={busy()} onPress={() => void yes()} />
        <PageButton testID="returns-question-not-now" quiet label="Not now" onPress={notNow} />
      </View>
    </OpenPage>
  );
}

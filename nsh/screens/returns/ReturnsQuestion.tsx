// Asked once on each device, on a page of its own at Home, and only where the account's server offers it: whether the account keeps the
// returns, so that all devices have them, and with them the forms and tax facts of each year. An account that keeps its returns already is
// asked for the tax facts alone. Nothing leaves the device before Yes.
import { signal, View } from "nsh";
import { errorText } from "../../lib/errors";
import { store } from "../../shell/store";
import { Text } from "../../ui";
import { OpenPage, PageButton, PageHeading, SoftLine } from "../auth/parts";
import { FACTS_LINES, FACTS_TITLE, QUESTION_TITLE, questionLines } from "./online";

export function ReturnsQuestion() {
  const busy = signal(false);
  const failed = signal("");
  const factsAlone = () => store.returnsOnline().ask_facts;
  const yes = async () => {
    if (busy()) return;
    busy.set(true);
    failed.set("");
    try {
      if (store.returnsOnline().facts_offered) await store.writeAsync("keep_returns_online", true, false, true);
      else await store.writeAsync("keep_returns_online", true, false);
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
      <PageHeading testID="returns-question-title">{factsAlone() ? FACTS_TITLE : QUESTION_TITLE}</PageHeading>
      <View class="w-full gap-2">
        <Each of={factsAlone() ? [...FACTS_LINES] : questionLines(store.returnsOnline())} key={(line) => line}>
          {(line) => <SoftLine size={15}>{line()}</SoftLine>}
        </Each>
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

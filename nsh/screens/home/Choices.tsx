// Home's row for what waits in Filings under "Choose which one to keep". Nothing while nothing waits, and in a taxpayer client's session.
import { computed, View } from "nsh";
import { go, store } from "../../shell";
import { Icon, ListGroup, ListRow, Text } from "../../ui";
import { returnsToChoose, yearsToChoose } from "../returns/waiting";
import { choicesTitle } from "../returns/yearDiffers";

export function Choices() {
  const title = computed(() =>
    choicesTitle(returnsToChoose([...store.returns("filed"), ...store.returns("saved")]).length, yearsToChoose().map(({ d }) => d.year)));
  return (
    <If when={title()}>
      {(said) => (
        <View class="mt-6 w-full">
          <ListGroup testID="home-choices">
            <ListRow testID="home-choices-open" accessibilityLabel={`${said()}. Open Filings`} onPress={() => go("filings")}>
              <Icon name="triangle-alert" tone="warning" />
              <View class="min-w-0 flex-1 gap-0.5">
                <Text testID="home-choices-title" variant="emph">{said()}</Text>
                <Text variant="meta" tone="fg2">Not the same on all your devices. Nothing was replaced. Choose which one to keep in Filings.</Text>
              </View>
              <Icon name="chevron-right" tone="fg3" />
            </ListRow>
          </ListGroup>
        </View>
      )}
    </If>
  );
}

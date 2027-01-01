// "Tax year 2027 is not added yet": a row for each taxpayer that has an earlier year and not this one, with the one press that adds it
// with its latest year's forms (as Add year on the Forms tab does with Copy on). On Home, and in the Calendar where this year is
// empty. "Not now" puts the row away for that taxpayer and year on this device; Add year on the Forms tab stays.
import { View } from "nsh";
import { errorText } from "../lib/errors";
import { yearAddedText } from "../screens/taxpayer/logic";
import { AppButton, Icon, ListGroup, ListRow, phoneLayout, Text } from "../ui";
import { app, toast } from "./app";
import { today } from "./clock";
import { type MissingYear as Missing, missingYears } from "./yearsMissing";
import { store } from "./store";

/** The rows to offer: the owner's only, and of `roots` when the page shows some taxpayers. */
export function missingYearRows(roots: ReadonlySet<string> | null = null): Missing[] {
  if (app.isClientSession()) return [];
  return missingYears(store, today().getFullYear(), app.yearsPutAway()).filter((m) => roots === null || roots.has(m.taxpayer.tin_root));
}

/** Adds the year to each of the taxpayer's branches that lacks it, with the forms of its latest year. */
function add(m: Missing): void {
  try {
    const added = m.tins.map((tin) => store.write("add_tax_year", tin, m.year, true));
    toast(m.tins.length === 1 ? yearAddedText(m.year, added[0]!) : `${m.year} added to ${m.tins.length} branches of ${m.taxpayer.name}.`);
  } catch (e) {
    toast(errorText(e), "triangle-alert");
  }
}

export function MissingYearRows(props: { roots?: ReadonlySet<string> | null; class?: string }) {
  const rows = () => missingYearRows(props.roots ?? null);
  return (
    <If when={rows().length > 0}>
      <View class={`w-full ${props.class ?? ""}`}>
        <ListGroup testID="missing-year">
          <Each of={rows()} key={(m) => m.taxpayer.tin_root}>
            {(m) => (
              // On a phone the buttons stand under the words: beside them the words would be cut.
              <ListRow testID={`missing-year-${m().taxpayer.tin_root}`} class={phoneLayout() ? "flex-wrap justify-end" : undefined}>
                <View class={phoneLayout() ? "w-full flex-row items-start gap-3" : "min-w-0 flex-1 flex-row items-center gap-3"}>
                  <Icon name="calendar" tone="fg2" />
                  <View class="min-w-0 flex-1">
                    <Text variant="control" testID={`missing-year-${m().taxpayer.tin_root}-title`}>{`Tax year ${m().year} is not added yet`}</Text>
                    <Text variant="meta" tone="fg3">{`${m().taxpayer.name} · with the forms of ${m().from.join(" and ")}`}</Text>
                  </View>
                </View>
                <AppButton testID={`missing-year-${m().taxpayer.tin_root}-later`} label="Not now" variant="ghost" size="sm" onPress={() => app.putYearAway(m().taxpayer.tin_root, m().year)} />
                <AppButton testID={`missing-year-${m().taxpayer.tin_root}-add`} label={`Add ${m().year}`} variant="primary" size="sm" onPress={() => add(m())} />
              </ListRow>
            )}
          </Each>
        </ListGroup>
      </View>
    </If>
  );
}

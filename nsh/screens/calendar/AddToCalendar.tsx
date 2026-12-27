// "Add to my calendar": the open deadlines the page shows, saved as one calendar file. The person opens the file; the app never
// touches a calendar, so nothing here asks for a permission or an account.
import { platform, signal, View } from "nsh";
import { type DeadlineRow, revealInFolder } from "../../bir";
import { errorText } from "../../lib/errors";
import { store, toast, today } from "../../shell";
import { AppButton, Text } from "../../ui";
import { calendarFile, calendarFileName, calendarFileRows } from "./ics";
import { plural } from "./rows";

const busy = signal(false);

/** What to do with the saved file, in the words of the system it was saved on. */
function saved(path: string | undefined): void {
  if (!platform.desktop) {
    toast(`Saved to ${path ?? "your files"}. Open the file to add it to your calendar.`, "circle-check");
    return;
  }
  toast("Saved. Open the file to add it to your calendar.", "circle-check", path
    ? {
        label: "Open folder",
        onPress: () => {
          try {
            revealInFolder(path);
          } catch (error) {
            toast(errorText(error), "triangle-alert");
          }
        },
      }
    : undefined);
}

async function save(rows: readonly DeadlineRow[], fileName: string): Promise<void> {
  if (busy() || rows.length === 0) return;
  busy.set(true);
  try {
    const done = await store.writeAsync("export_calendar", fileName, calendarFile(rows, new Date()));
    if (done.kind === "exported") saved(done.path);
  } catch (error) {
    toast(errorText(error), "triangle-alert");
  } finally {
    busy.set(false);
  }
}

/** An iPhone or iPad shows a calendar file saved in Files but has no way to add it to a calendar (tried on iOS 26.5), so the
 *  button stays away there. */
const canAddFile = () => platform.os !== "ios";

/** The button and its one line. `rows` are the deadlines shown; `month` (1-12) when they are of one month. */
export function AddToCalendar(props: { rows: readonly DeadlineRow[]; year: number; month?: number; class?: string }) {
  if (!canAddFile()) return null;
  const open = () => calendarFileRows(props.rows, today());
  return (
    <View testID="calendar-export" class={`w-full flex-row flex-wrap items-center gap-x-3 gap-y-1.5 ${props.class ?? ""}`}>
      <AppButton
        testID="calendar-export-save"
        label={open().length > 0 ? `Add ${plural(open().length, "deadline")} to my calendar` : "Add to my calendar"}
        icon="calendar"
        size="sm"
        disabled={open().length === 0 || busy()}
        onPress={() => void save(open(), calendarFileName(props.year, props.month))}
      />
      <Text variant="meta" tone="fg3" class="min-w-0 shrink">
        {open().length > 0 ? "Saves a copy. If a date changes here, add it again." : "Nothing shown here is still to file."}
      </Text>
    </View>
  );
}

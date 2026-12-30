// What the BIR has of a return that another account filed and whose boxes do not match it: the filled boxes of the file that was sent, in its
// order, read only.
import { computed, View } from "nsh";
import { bir } from "../../bir";
import { ListGroup, ListRow, Sheet, Text } from "../../ui";

/** `filing`: which one is open, or null. */
export function FiledBoxes(props: { filing: { id: string; title: string } | null; onClose: () => void }) {
  const boxes = computed(() => (props.filing ? bir.boxes_of_filing(props.filing.id).map((box, at) => ({ ...box, at })) : []));
  return (
    <Sheet testID="filed-boxes" title={`${props.filing?.title ?? ""}, as the BIR has it`} open={props.filing !== null} onOpenChange={(open) => !open && props.onClose()}>
      <ListGroup>
        <Each of={boxes()} key={(box) => box.at}>
          {(box) => (
            <ListRow testID={`filed-box-${box().at}`}>
              <View class="min-w-0 flex-1 gap-0.5">
                <Text variant="meta" tone="fg2">{box().label}</Text>
                <Text variant="control" class="tabular-nums">{box().value}</Text>
              </View>
            </ListRow>
          )}
        </Each>
      </ListGroup>
    </Sheet>
  );
}

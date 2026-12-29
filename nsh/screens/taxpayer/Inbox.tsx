// Confirmation inbox (old inboxBody, P2-5): the mailbox this branch's BIR receipts are tracked through. The app password's
// provider and credentials (masked; the host answers only whether one is stored), Verify, Check now and the tracking switch,
// all through bir-core's fetch and confirm path.
import { openUrl, View } from "nsh";
import { shortDate } from "../../lib/dates";
import { app, store } from "../../shell";
import { AppButton, Field, FieldCell, FieldGrid, RadioGroup, Switch, Text, TextField, TOUCH } from "../../ui";
import { checkInboxNow, setTracking, shared, verifyInbox } from "./actions";
import { trackingLine } from "./logic";
import { MAIL_PROVIDERS, mailProvider, mailProviderFor } from "./mailProviders";
import type { PageState } from "./page";

export function InboxBody(props: { s: PageState }) {
  const s = props.s;
  const tin = () => app.branch()?.tin ?? "";
  const st = () => store.inboxState(app.branch()?.tin);
  const ed = () => s.inbox();
  const shownProvider = () => mailProviderFor(st()?.imap_host, st()?.imap_port);
  const editProvider = () => mailProvider(ed()?.provider ?? shownProvider().key);
  const providerChoices = () =>
    MAIL_PROVIDERS.map((provider) => ({
      value: provider.key,
      label: provider.label,
      disabled: provider.disabled,
      hint: provider.key === "microsoft" ? provider.hint : undefined,
    }));
  return (
    <View testID="tp-inbox" class="w-full">
      <FieldGrid>
        <FieldCell full>
          <If when={ed()} else={<Field label="Mail provider" value={shownProvider().label} />}>
            <Field label="Mail provider">
              <RadioGroup
                testID="tp-inbox-provider"
                options={providerChoices()}
                value={editProvider().key}
                onChange={(key) => s.pickInboxProvider(key)}
              />
            </Field>
          </If>
        </FieldCell>
        <FieldCell>
          <If when={ed()} else={<Field label="User name" value={st()?.imap_login || st()?.inbox_email || "Not set"} />}>
            <Field label="User name / inbox email">
              <TextField testID="tp-inbox-email" accessibilityLabel="User name or inbox email" hint={editProvider().userRule} value={ed()?.email ?? ""} onChange={(v) => s.setInbox("email", v)} />
            </Field>
          </If>
        </FieldCell>
        <If when={!ed()}>
          <FieldCell>
            <Field label="IMAP server" value={st()?.imap_host} />
          </FieldCell>
          <FieldCell>
            <Field label="Port" value={String(st()?.imap_port ?? 993)} />
          </FieldCell>
        </If>
        <If when={ed()}>
          <If
            when={editProvider().key === "other"}
            else={
              <FieldCell>
                <Field label="IMAP server and port" value={`${editProvider().server ?? ""} · ${editProvider().port ?? 993}`} />
              </FieldCell>
            }
          >
            <FieldCell>
              <Field label="IMAP server">
                <TextField testID="tp-inbox-host" accessibilityLabel="IMAP server" value={ed()?.host ?? ""} onChange={(v) => s.setInbox("host", v)} />
              </Field>
            </FieldCell>
            <FieldCell>
              <Field label="Port">
                <TextField testID="tp-inbox-port" accessibilityLabel="IMAP port" hint="SSL/TLS on connect; usually 993" value={ed()?.port ?? "993"} onChange={(v) => s.setInbox("port", v)} />
              </Field>
            </FieldCell>
          </If>
        </If>
        <FieldCell full>
          <If when={ed()} else={<Field label="App password" value={st()?.has_app_password ? "Stored" : "Not set"} />}>
            <Field label="App password" error={ed()?.error ?? undefined}>
              <TextField
                testID="tp-inbox-password"
                accessibilityLabel="App password"
                masked
                placeholder={st()?.has_app_password ? "Leave empty to keep the stored password" : "App password"}
                value={ed()?.password ?? ""}
                onChange={(v) => s.setInbox("password", v)}
                error={Boolean(ed()?.error)}
              />
            </Field>
          </If>
        </FieldCell>
        <If when={st()?.last_check_at}>
          <FieldCell>
            <Field label="Last check" value={`${shortDate(st()?.last_check_at)}${st()?.last_check_status ? ` — ${st()?.last_check_status}` : ""}`} />
          </FieldCell>
        </If>
      </FieldGrid>
      <If when={ed()}>
        <Text testID="tp-inbox-provider-hint" variant="meta" tone="fg3" class="mt-2">
          {editProvider().hint}
        </Text>
        <Text testID="tp-inbox-password-storage" variant="meta" tone="fg3" class="mt-2">
          The password is saved only on this device in Buwiz Forms' local database and is sent only to the mail server. On phones and tablets that database is left out of device backups; on computers your own backups include it.
        </Text>
        <If when={editProvider().appPasswordUrl}>
          <View class="mt-2">
            <AppButton
              testID="tp-inbox-provider-link"
              label={`Open ${editProvider().label} app-password instructions`}
              variant="ghost"
              size="sm"
              onPress={() => {
                const url = editProvider().appPasswordUrl;
                if (url) void openUrl(url);
              }}
            />
          </View>
        </If>
      </If>
      <View class="mt-3 flex-row flex-wrap items-center gap-2">
        <If when={ed()}>
          <AppButton testID="tp-inbox-cancel" label="Cancel" variant="ghost" size="sm" onPress={() => s.inbox.set(null)} />
          <AppButton testID="tp-inbox-save" label="Save" variant="primary" size="sm" icon="save" onPress={s.saveInbox} />
        </If>
        <If when={!ed()}>
          <AppButton testID="tp-inbox-edit" label="Edit credentials" variant="ghost" size="sm" icon="pencil" onPress={() => s.startInboxEdit()} />
        </If>
        <AppButton testID="tp-inbox-verify" label="Verify connection" size="sm" disabled={shared.inboxBusy()} onPress={() => void verifyInbox(tin())} />
        <AppButton testID="tp-inbox-check" label="Check now" variant="ghost" size="sm" icon="search" disabled={shared.inboxBusy()} onPress={() => void checkInboxNow(tin())} />
      </View>
      <View class="mt-3 flex-row items-center gap-3">
        <Switch testID="tp-inbox-tracking" checked={Boolean(st()?.tracking_enabled)} onChange={(on) => setTracking(tin(), on)} label="Receipt tracking" />
        <Text variant="control">Receipt tracking</Text>
      </View>
      <If when={shared.inboxMsg()}>
        <Text testID="tp-inbox-msg" variant="meta" tone={shared.inboxMsg()?.ok ? "success" : "danger"} class="mt-2">{shared.inboxMsg()?.text ?? ""}</Text>
      </If>
      <If when={TOUCH}>
        <Text testID="tp-inbox-device-note" variant="meta" tone="fg3" class="mt-2">
          On this device the inbox is checked only while Buwiz Forms is open, with an app password.
        </Text>
      </If>
      <Text testID="tp-inbox-status" variant="meta" tone={st()?.tracking_enabled ? "success" : "fg3"} class="mt-2">
        {trackingLine({
          tracking_enabled: Boolean(st()?.tracking_enabled),
          verification_needed: Boolean(st()?.verification_needed),
          verification_message: st()?.verification_message ?? "",
          still_pending: Boolean(st()?.still_pending),
          past_window: Boolean(st()?.past_window),
          window_days: st()?.window_days ?? 30,
        })}
      </Text>
      <If when={(st()?.skipped_too_large ?? 0) + (st()?.skipped_size_unknown ?? 0) > 0}>
        <Text testID="tp-inbox-skips" variant="meta" tone="fg3" class="mt-1">
          {`Receipt mail skipped: ${st()?.skipped_too_large ?? 0} too large, ${st()?.skipped_size_unknown ?? 0} size unknown.`}
        </Text>
      </If>
    </View>
  );
}

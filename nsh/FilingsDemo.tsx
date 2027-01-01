// A test fixture, not a screen: the frame over a scratch database for screens/filings/*.test.tsx and shots/filings.test.tsx.
// What a test asks for goes in `open(entry, { host: { params } })`:
//   seed   "full" (default): the demo taxpayer, her Cebu branch, a second taxpayer and seven returns (screens/filings/seed.ts IDS)
//          "none": the demo taxpayer alone, no returns
//   start  the dev route (default "view=filings")
//   go     params to open Filings with once the frame is up, as a navigation preset: { statuses: ["Draft"], updatedMonth: "2026-11" }
//   generated  true: one generated Queued return joins the list in the store's cache a moment after the start. Real-window shots only:
//          the dry-run submission worker sends a queued return at once (a headless test pins the worker elsewhere, see Filings.test.tsx)
//   legacy "rows": bir.list_legacy_filed_returns answers the returns imported from the old program (LEGACY below: the demo taxpayer's head
//          office and Cebu branch, one for the second taxpayer); "second": only the second taxpayer's. Default: the host's own answer
//          (none: nothing was imported). An import cannot be made through the host here (the folder dialog is the host's), so a test
//          stands in for the host's answer, as SettingsDemo does for the import.
//   send   true: bir.list_returns answers the send states the worker leaves (SENDS below) on four seeded returns: the 2551Q draft
//          refused, the queued 1601C with an unknown outcome, the Cebu 2551Q held and the second taxpayer's 1601C waiting for its next
//          try (those two as Queued). A worker that leaves them cannot run here (nothing is sent from a test), so a test stands in for it.
//   years   true: beside differs, the tax facts of 2026 are not the same on another device (faked); "kept": a sent return carries the rate
//   differs true: the account has another version of the 2551Q draft and another Cebu 2551Q (faked); the answer to either is taken
//   opens  true: the confirmed 1701Q has real content, so its page opens
//   dry    true: bir.list_returns answers the seeded Submitted 2550Q as the dry-run worker leaves it (send "test_sent": only simulated,
//          nothing reached BIR); the cards show "Test send: not filed". The page's save never stores a dry-run fact, so a test stands in for the worker.
// It sits at the nsh root because a real-window run serves assets (fonts, icons) from the entry's folder down.
import { batch, effect, host, mount, signal, untracked, View } from "nsh";
import "./theme/fonts";
import { bir, type AccountConfirmationRow, type AccountFiling, type LegacyFiledReturn, type ReturnDiffers, type ReturnRow, type SendState, type YearDiffers } from "./bir";
import { createDemoTaxpayer, DEMO } from "./bir/testing";
import { CEBU, confirmedReturn, IDS, SECOND, seedFilings } from "./screens/filings/seed";
import { go, store } from "./shell";
import { app } from "./shell/app";
import { Shell } from "./shell/Shell";

interface Params {
  seed?: "full" | "none";
  start?: string;
  go?: Record<string, unknown>;
  generated?: boolean;
  legacy?: "rows" | "second";
  elsewhere?: "rows";
  send?: boolean;
  dry?: boolean;
  differs?: boolean;
  years?: true | "kept";
  opens?: boolean;
  /** With `opens`: another account filed the confirmed return for the owner. */
  forYou?: boolean;
  confirmation?: boolean;
  taxpayerScope?: string;
}

const sendOf = (stage: SendState["stage"], line: string, code: string | null = null): SendState => ({
  stage, line, code, next_try_at: stage === "held" || stage === "waiting" ? "2026-11-24T07:40:00+00:00" : null, can_resolve: stage === "needs_attention",
});
/** The send states the host answers on four seeded returns (param `send`), and the status each then has. */
const SENDS: Record<number, { status: string; send: SendState }> = {
  [IDS.draft]: { status: "Draft", send: sendOf("refused", "This TIN is not on your Buwiz account.", "tin_not_active") },
  [IDS.queued]: { status: "Queued", send: sendOf("needs_attention", "The BIR may have received this return. Check for the BIR's confirmation email before sending it again.") },
  [IDS.cebu]: { status: "Queued", send: sendOf("held", "Buwiz is holding sends for now.") },
  [IDS.second]: { status: "Queued", send: sendOf("waiting", "Not sent yet: BIR is not accepting returns right now. It tries again by itself.") },
};

/** bir.list_returns with SENDS on its rows. */
function answerSends(): void {
  const real = bir.list_returns;
  const table = bir as unknown as Record<string, typeof bir.list_returns>;
  table.list_returns = (which) => real(which).map((r) => (SENDS[r.id] ? { ...r, ...SENDS[r.id] } : r));
}

/** bir.list_returns with the seeded Submitted return answered as a dry-run send (param `dry`). */
function answerDryRun(): void {
  const real = bir.list_returns;
  const table = bir as unknown as Record<string, typeof bir.list_returns>;
  const dry = sendOf("test_sent", "Test send: not filed. Nothing reached the BIR.");
  table.list_returns = (which) => real(which).map((r) => (r.id === IDS.submitted ? { ...r, send: dry } : r));
}

const CONFIRMATION: AccountConfirmationRow = {
  id: "confirmation-demo", tin: DEMO.tin, file_name: "00012345300000-1701v2018-012026#000123453@buwiz.com#.xml", form_type: "1701v2018", period: "012026",
  bir_received_at: 1792500000, received_at: 1792500030, stored_at: 1792500060, size_bytes: 1200,
  sent_through_share: false, match_state: "matched", receipt_id: 1, raw_fetched: false,
};
const UNMATCHED_CONFIRMATION: AccountConfirmationRow = {
  ...CONFIRMATION, id: "confirmation-unmatched", match_state: "unmatched", receipt_id: null,
};

/** bir.list_returns with a matched account confirmation, and one unmatched confirmation in the account list. */
function answerConfirmation(): void {
  const real = bir.list_returns;
  const table = bir as unknown as Record<string, typeof bir.list_returns>;
  table.list_returns = (which) => real(which).map((r) => (r.id === IDS.confirmed ? { ...r, account_confirmation: CONFIRMATION } : r));
  const confirmations = bir as unknown as Record<string, typeof bir.list_account_confirmations>;
  confirmations.list_account_confirmations = () => [UNMATCHED_CONFIRMATION];
}

/** What the host answers for a TIN once the old program's folder was imported (made up: the demo taxpayers, their branch). */
const legacy = (id: number, form: string, code: string | null, period: string, extra: Partial<LegacyFiledReturn> = {}): LegacyFiledReturn => ({
  id, form, form_code: code, period, amendment_version: null, email_copy: false, imported_at: "2026-11-14 12:00:00",
  source_file: `demo-${id}.xml`, ...extra,
});
const LEGACY: Record<string, LegacyFiledReturn[]> = {
  [DEMO.tin]: [
    legacy(1, "1601Cv2018", "1601C", "062025"),
    legacy(2, "1601Cv2018", "1601C", "062025", { amendment_version: 2 }),
    legacy(3, "1601Cv2018", "1601C", "062025", { email_copy: true }),
    legacy(4, "2550Qv2018", "2550Q", "032025"),
    legacy(5, "1701v2018", "1701", "2024", { imported_at: "2026-11-13 12:00:00" }),
    legacy(6, "9999Xv2000", null, "2023", { imported_at: "2026-11-13 12:00:00" }),
  ],
  [CEBU.tin]: [legacy(7, "1601Cv2018", "1601C", "072025")],
  [SECOND.tin]: [legacy(8, "2551Qv2018", "2551Q", "2025Q3")],
};

/** The host's answer for a TIN, from LEGACY (all of it, or the second taxpayer's alone). */
function answerLegacy(only: "rows" | "second"): void {
  const table = bir as unknown as Record<string, (tin: string) => LegacyFiledReturn[]>;
  table.list_legacy_filed_returns = (tin) => (only === "second" && tin !== SECOND.tin ? [] : (LEGACY[tin] ?? []));
}

/** What Buwiz has on record of the demo taxpayer from other devices (made up). "It did not arrive" takes the first one off it. */
const ELSEWHERE: AccountFiling[] = [
  { id: "f-1", form: "1601C", form_name: "", period: "102026", amended: false, state: "maybe_filed", by: "you", filed_at: null, file: false },
  { id: "f-2", form: "1701Q", form_name: "", period: "2026Q2", amended: true, state: "confirmed", by: "owner", filed_at: 1786521600, file: false },
  { id: "f-3", form: "1601C", form_name: "", period: "072026", amended: false, state: "filed", by: "another_account", filed_at: 1786521600, file: true },
];

const BOXES = [
  { label: "1 For the Month (MM/YYYY)", value: "07/2026" },
  { label: "6 Taxpayer Identification Number (TIN)", value: "000-123-453-00000" },
  { label: "8 Withholding Agent's Name", value: "SANTOS, JUANA" },
  { label: "14 Total Amount of Compensation", value: "85,000.00" },
  { label: "36 TOTAL AMOUNT STILL DUE", value: "4,250.00" },
];

function answerElsewhere(): void {
  let rows = ELSEWHERE;
  const table = bir as unknown as Record<string, unknown>;
  table.list_account_filings = (tin: string) => (tin === DEMO.tin ? rows : []);
  table.boxes_of_filing = () => BOXES;
  table.filing_not_arrived = async (id: string) => {
    rows = rows.filter((row) => row.id !== id);
  };
}

/** The confirmed return as the host answers one that another account filed for the owner. */
function answerForYou(): void {
  const [list, open] = [bir.list_returns, bir.screen_form_open];
  const table = bir as unknown as Record<string, unknown>;
  table.list_returns = (which: Parameters<typeof list>[0]): ReturnRow[] =>
    list(which).map((row) => (row.id === IDS.confirmed ? { ...row, filed_elsewhere: "account" } : row));
  table.screen_form_open = async (...args: Parameters<typeof open>) => {
    const opened = await open(...args);
    const not_in_file = ["the payment details", "who signed", "the tax agent"];
    return opened.status === "Confirmed" ? { ...opened, filed_for_you: { not_in_file } } : opened;
  };
}

function answerDiffers(): void {
  let differ: ReturnDiffers[] = [
    { return_id: "changed", why: "choose", draft_id: IDS.draft, total: 1500, version: 3, online: { changed_at: 1796011200, filed: true, total: 1750.5 } },
    { return_id: "two", why: "same_period", draft_id: IDS.cebu, total: 0, version: 1, online: { changed_at: 1796011200, filed: false, total: null } },
  ];
  const table = bir as unknown as Record<string, unknown>;
  table.returns_that_differ = () => differ;
  table.settle_return = (id: string) => {
    differ = differ.filter((one) => one.return_id !== id);
  };
}

function answerYears(kind: true | "kept"): void {
  let differ: YearDiffers[] = [
    {
      tin: DEMO.tin.replace(/\D/g, ""), year: 2026, version: 4, facts: kind === "kept" ? ["income_tax_election"] : ["income_tax_election", "eopt_tier"], fixed: kind === "kept" ? ["income_tax_election"] : [],
      here: { income_tax_election: "EightPercent", eopt_tier: "Micro" }, other: { income_tax_election: "GraduatedUnspecified", eopt_tier: "Small" },
    },
  ];
  const table = bir as unknown as Record<string, unknown>;
  table.years_that_differ = () => differ;
  table.settle_year = () => {
    differ = [];
  };
}

/** A generated queued return (not in the database): what a window shows for the moment the worker has not taken one. */
const QUEUED: ReturnRow = {
  id: 9001, tin: DEMO.tin, tin_root: "000123453", branch_code: "00000", branch_name: "Head office", taxpayer_name: "Juana Santos", branch_count: 2,
  form_code: "1601C", taxable_year: 2026, period: 10, period_label: "October 2026", status: "Queued", updated_at: "2026-11-14 09:30:00", return_key: 10, submitted_via_relay: false, confirmation_owner_only: false, send: null, account_confirmation: null,
};

function Demo() {
  const p = host.params as Params;
  if (p.legacy) answerLegacy(p.legacy);
  if (p.elsewhere) answerElsewhere();
  if (p.send) answerSends();
  if (p.dry) answerDryRun();
  if (p.differs) answerDiffers();
  if (p.years) answerYears(p.years);
  if (p.forYou) answerForYou();
  if (p.confirmation) answerConfirmation();
  const ready = signal(!p.opens);
  if (p.opens) {
    void confirmedReturn().then((content) => {
      seedFilings(content);
      ready.set(true);
    });
  } else if (p.seed === "none") createDemoTaxpayer();
  else seedFilings();
  if (p.taxpayerScope) {
    const root = p.taxpayerScope;
    effect(() => {
      if (!app.booted()) return;
      untracked(() => app.startSession({ kind: "taxpayer", root }));
    });
  }
  if (p.go) {
    const params = p.go;
    effect(() => {
      if (!app.booted()) return;
      untracked(() => go("filings", params));
    });
  }
  if (p.generated) {
    effect(() => {
      if (!app.booted()) return;
      untracked(() =>
        setTimeout(() => {
          // One batch: what reads the list must not re-read it between the forget and our answer.
          batch(() => {
            store.forget("returns:filed");
            store.read("returns:filed", () => [...bir.list_returns("filed"), QUEUED], []);
          });
        }, 200),
      );
    });
  }
  return (
    <View class="flex-1">
      <If when={ready()}>
        <Shell start={p.start ?? "view=filings"} polling={false} />
      </If>
    </View>
  );
}

mount(Demo);

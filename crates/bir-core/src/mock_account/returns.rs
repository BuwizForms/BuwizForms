//! The returns an account keeps online (relay-protocol.md, section 5.6), as the server answers them: its checks in its
//! order, its codes and limits. Kept in plaintext and in memory alone.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{
    Claim, Request, Response, ShareGrant, State, TinState, api_error, confirmation_account,
    is_practice, json_response, own_profile, per_sign_in, unix_now,
};
use crate::filings::without_amendment;
use crate::returns::{DEVICE_FIELDS, FILED_FIELDS, KeptState, PaidMark, RECORD_FIELDS, ROW_FIELDS};

const PATH: &str = "/api/returns";
const MAX_BYTES: usize = 512 * 1024;
/// Few, so that a test sees more than one page. The marker after the last one stays a change behind, as the server's
/// stays 30 seconds: what changed last is listed again.
const PAGE: usize = 2;
const HOUR: Duration = Duration::from_secs(3600);

/// How many returns one TIN may keep and how much one account, and how often an account saves.
#[derive(Clone, Copy, Debug)]
pub struct ReturnLimits {
    pub count: usize,
    pub bytes: usize,
    pub saves: usize,
}

impl Default for ReturnLimits {
    fn default() -> Self {
        Self {
            count: 2000,
            bytes: 256 * 1024 * 1024,
            saves: 2000,
        }
    }
}

/// What the server holds of all accounts.
#[derive(Default)]
pub(super) struct Returns {
    on: HashSet<String>,
    /// By account and id.
    kept: BTreeMap<(String, String), Kept>,
    /// Counts the changes: the order of the list.
    changes: usize,
    saves: HashMap<String, Vec<Instant>>,
    /// How often an account asked what waits to be handed over.
    pub(super) hand_over_reads: usize,
}

impl Returns {
    pub(super) fn forget(&mut self) {
        self.kept.clear();
    }
}

struct Kept {
    /// Root and branch: the return stays with its TIN when that leaves the account and comes back as another row.
    tin: (String, String),
    form: String,
    period: String,
    state: String,
    version: i64,
    /// None: a mark. It says whether the person stopped (`true`) or deleted the return.
    content: Result<Value, bool>,
    change: usize,
    changed_at: i64,
    /// Another account filed it for the owner.
    handed_over: bool,
}

impl Kept {
    fn json(&self, id: &str, row: &str, whole: bool) -> Value {
        let content = match &self.content {
            Err(stopped) => {
                return json!({"id": id, "deleted": true, "stopped": stopped, "version": self.version,
                              "changed_at": self.changed_at});
            }
            Ok(content) => content,
        };
        let mut answer = json!({"id": id, "deleted": false, "tax_profile_id": row, "form": self.form,
            "period": self.period, "state": self.state, "version": self.version, "size": content.to_string().len(),
            "handed_over": self.handed_over, "changed_at": self.changed_at});
        if whole {
            answer["content"] = content.clone();
        }
        answer
    }
}

/// `1701Qv2018` and `1701Q` are one form.
fn family(form: &str) -> &str {
    form.split('v').next().unwrap_or(form)
}

/// What the other account of a share may view until the owner chooses.
pub(super) fn nothing_shown() -> Value {
    json!({"view": "none", "forms": []})
}

/// The live shares of the caller's own row `id`, or why there are none to answer.
fn shared_row(r: &Request, state: &State, id: &str) -> Result<(String, Claim), Response> {
    let (_, account, index) = own_profile(r, state, id)?;
    Ok((account, state.claims[index].clone()))
}

fn share_json(state: &State, share: &ShareGrant) -> Value {
    let email = |account: &str| {
        let mut users = state.users.values();
        users
            .find(|user| user.id == account)
            .map(|user| user.email.clone())
    };
    let grantee = email(&share.grantee_account).unwrap_or_default();
    let offered = state.options.returns_online
        && !email(&share.owner_account).is_some_and(|owner| is_practice(state, &owner));
    let row = (state.claims.iter()).find(|claim| {
        claim.account == share.grantee_account
            && claim.root == share.root
            && claim.branch == share.branch
    });
    let mut answer = json!({
        "id": share.id, "role": share.role, "since": share.since, "grantee_email": grantee,
        "grantee_tax_profile_id": row.map(|row| row.id.clone()),
        "tin_masked": format!("***-***-{}-{}", &share.root[6..], share.branch),
    });
    if offered || share.returns["view"] != "none" {
        answer["returns"] = share.returns.clone();
    }
    answer
}

/// `GET /api/tax-profiles/{id}/grants`.
pub(super) fn shares(r: &Request, state: &State, id: &str) -> Response {
    let (account, row) = match shared_row(r, state, id) {
        Ok(found) => found,
        Err(refused) => return refused,
    };
    let shares: Vec<Value> = (state.shares.iter())
        .filter(|share| {
            share.owner_account == account && share.root == row.root && share.branch == row.branch
        })
        .map(|share| share_json(state, share))
        .collect();
    json_response(200, json!({ "grants": shares }))
}

/// `PUT /api/tax-profiles/{id}/grants/{grant_id}/returns`.
pub(super) fn show(r: &Request, state: &mut State, id: &str, share: &str) -> Response {
    shown(r, state, id, share).unwrap_or_else(|refused| refused)
}

fn shown(r: &Request, state: &mut State, id: &str, share: &str) -> Result<Response, Response> {
    let (account, row) = shared_row(r, state, id)?;
    let asked: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    let mut forms: Vec<&str> = (asked["forms"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    forms.sort_unstable();
    forms.dedup();
    let view = asked["view"].as_str().unwrap_or_default();
    let fits = match view {
        "none" | "all" => forms.is_empty(),
        "forms" => !forms.is_empty(),
        _ => false,
    };
    if !fits {
        return Err(bad(
            "bad_view",
            "view must be none, all, or forms with at least one form",
        ));
    }
    let known = crate::returns::filed_forms();
    if !forms.iter().all(|form| known.contains(form)) {
        return Err(bad("bad_form", "a form is named by its code"));
    }
    let owner = (state.users.values()).find(|user| user.id == account);
    let practice = owner.is_some_and(|owner| is_practice(state, &owner.email));
    if view != "none" {
        if !state.options.returns_online || practice {
            return Err(api_error(
                403,
                "returns_off",
                "Returns are not kept online.",
            ));
        }
        if !state.returns.on.contains(&account) {
            return Err(api_error(403, "returns_not_on", "Turn it on first."));
        }
    }
    let choice = json!({"view": view, "forms": forms});
    let share = (state.shares.iter_mut())
        .find(|one| {
            one.id == share
                && one.owner_account == account
                && one.root == row.root
                && one.branch == row.branch
        })
        .ok_or_else(not_found)?;
    share.returns = choice;
    let share = share.clone();
    Ok(json_response(
        200,
        json!({"grant": share_json(state, &share)}),
    ))
}

/// The owner stopped: who starts again chooses again.
fn show_nothing(state: &mut State, account: &str) {
    for share in &mut state.shares {
        if share.owner_account == account {
            share.returns = nothing_shown();
        }
    }
}

/// The account's rows by TIN and branch.
fn rows(state: &State, account: &str) -> BTreeMap<(String, String), String> {
    (state.claims.iter())
        .filter(|claim| claim.account == account)
        .map(|claim| ((claim.root.clone(), claim.branch.clone()), claim.id.clone()))
        .collect()
}

/// A shared TIN counts as verified while its owner's is.
fn is_verified(state: &State, claim: &Claim) -> bool {
    let of_tin = |root: &str, branch: &str| root == claim.root && branch == claim.branch;
    let approved = |account: &str| {
        (state.claims.iter()).any(|other| {
            other.account == account
                && of_tin(&other.root, &other.branch)
                && other.state == TinState::Approved
        })
    };
    approved(&claim.account)
        || state.shares.iter().any(|share| {
            share.grantee_account == claim.account
                && of_tin(&share.root, &share.branch)
                && approved(&share.owner_account)
        })
}

fn bad(code: &str, message: &str) -> Response {
    api_error(400, code, message)
}

fn not_found() -> Response {
    api_error(404, "not_found", "Not found.")
}

fn with(status: u16, code: &str, message: &str, name: &str, value: Value) -> Response {
    json_response(
        status,
        json!({"error": {"code": code, "message": message}, name: value}),
    )
}

/// Every call under `/api/returns`; `None` for another path.
pub(super) fn answer(
    r: &Request,
    state: &mut State,
    path: &str,
    query: &HashMap<String, String>,
) -> Option<Response> {
    let rest = path.strip_prefix(PATH)?;
    let id = rest.strip_prefix('/');
    if id.is_none() && !rest.is_empty() {
        return None;
    }
    Some(answered(r, state, id, query).unwrap_or_else(|refused| refused))
}

/// A page of the returns for which `mine` names the asking account's row, in the order they changed. A marker of
/// another `stamp` begins the list again.
fn listed(
    all: &Returns,
    query: &HashMap<String, String>,
    stamp: u64,
    on: bool,
    mine: impl Fn(&str, &Kept) -> Option<String>,
) -> Result<Response, Response> {
    let marker = |since: &String| {
        let (change, of) = since.split_once('-')?;
        let (change, of): (usize, u64) = (change.parse().ok()?, of.parse().ok()?);
        Some(if of == stamp { change } else { 0 })
    };
    let since = query.get("since").map_or(Some(0), marker);
    let since =
        since.ok_or_else(|| bad("bad_request", "This page marker is not one Buwiz gave."))?;
    let mut news: Vec<(&str, &Kept, String)> = (all.kept.iter())
        .filter(|(_, kept)| kept.change > since)
        .filter_map(|((owner, id), kept)| Some((id.as_str(), kept, mine(owner, kept)?)))
        .collect();
    news.sort_by_key(|(_, kept, _)| kept.change);
    let more = news.len() > PAGE;
    news.truncate(PAGE);
    let last = news.last().map_or(since, |(_, kept, _)| kept.change);
    let next = last - usize::from(!more && last > since);
    let returns: Vec<Value> = (news.iter())
        .map(|(id, kept, row)| kept.json(id, row, false))
        .collect();
    Ok(json_response(
        200,
        json!({"returns": returns, "next": format!("{next}-{stamp}"), "more": more, "on": on}),
    ))
}

/// A return of `owner` for the TIN it shares with `grantee`, and what that account may view of all of them.
pub(super) fn keep_and_show(
    state: &mut State,
    owner: &str,
    grantee: &str,
    [form, period, kept_state]: [&str; 3],
    content: Value,
    view: Value,
) -> String {
    let id = |email: &str| state.users.get(email).map(|user| user.id.clone());
    let (owner, grantee) = (id(owner).unwrap(), id(grantee).unwrap());
    let share = (state.shares.iter_mut())
        .find(|share| share.owner_account == owner && share.grantee_account == grantee)
        .expect("the TIN is shared");
    share.returns = view;
    let all = &mut state.returns;
    all.changes += 1;
    let kept = Kept {
        tin: (share.root.clone(), share.branch.clone()),
        form: form.into(),
        period: period.into(),
        state: kept_state.into(),
        version: 1,
        content: Ok(content),
        change: all.changes,
        changed_at: unix_now(),
        handed_over: false,
    };
    let id = Uuid::new_v4().to_string();
    all.kept.insert((owner, id.clone()), kept);
    id
}

/// `GET /api/tax-profiles/{id}/owner-returns` and one of them: what the owner shows of a TIN shared with the caller.
pub(super) fn of_owner(
    r: &Request,
    state: &State,
    id: &str,
    one: Option<&str>,
    query: &HashMap<String, String>,
) -> Result<Response, Response> {
    let (account, row) = shared_row(r, state, id)?;
    let share = (state.shares.iter())
        .find(|share| {
            share.grantee_account == account && share.root == row.root && share.branch == row.branch
        })
        .filter(|share| share.returns["view"] != "none")
        .ok_or_else(not_found)?;
    let tin = (row.root.clone(), row.branch.clone());
    let shows = |owner: &str, kept: &Kept| {
        let forms = share.returns["forms"].as_array();
        let form = share.returns["view"] == "all"
            || forms.is_some_and(|forms| forms.iter().any(|form| form == family(&kept.form)));
        (owner == share.owner_account && kept.tin == tin && form).then(|| id.to_owned())
    };
    let Some(one) = one else {
        let mut stamp = DefaultHasher::new();
        share.returns.to_string().hash(&mut stamp);
        return listed(&state.returns, query, stamp.finish(), true, shows);
    };
    let found = (state.returns.kept.iter())
        .find(|((owner, id), kept)| id == one && shows(owner, kept).is_some());
    let (_, kept) = found.ok_or_else(not_found)?;
    Ok(json_response(
        200,
        json!({"return": kept.json(one, id, true)}),
    ))
}

fn answered(
    r: &Request,
    state: &mut State,
    id: Option<&str>,
    query: &HashMap<String, String>,
) -> Result<Response, Response> {
    let (_, account, email) = confirmation_account(r, state)?;
    let asked: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    let stops = r.method == "DELETE" || asked == json!({"on": false});
    if !stops && (!state.options.returns_online || is_practice(state, &email)) {
        return Err(api_error(
            403,
            "returns_off",
            "Returns are not kept online for this account.",
        ));
    }
    if r.method != "GET" && state.options.returns_busy {
        return Err(api_error(
            503,
            "busy",
            "Other changes of this account are still being saved.",
        ));
    }
    let id = match id {
        None => None,
        Some(id) => Some(Uuid::parse_str(id).map_err(|_| not_found())?.to_string()),
    };
    if stops && id.is_none() {
        show_nothing(state, &account);
    }
    let rows = rows(state, &account);
    let row = |kept: &Kept| rows.get(&kept.tin).cloned().unwrap_or_default();
    let all = &mut state.returns;
    match (r.method.as_str(), id) {
        ("PUT", None) => {
            let on = asked["on"]
                .as_bool()
                .filter(|_| asked.as_object().is_some_and(|asked| asked.len() == 1));
            let on =
                on.ok_or_else(|| bad("bad_request", "Send a JSON object with on, true or false."))?;
            match on {
                true => all.on.insert(account),
                false => all.on.remove(&account),
            };
            Ok(json_response(200, json!({"on": on})))
        }
        ("GET", None) => {
            // The list begins again once the account's TINs are others.
            let mut stamp = DefaultHasher::new();
            rows.hash(&mut stamp);
            let mine = |owner: &str, kept: &Kept| {
                (owner == account).then(|| rows.get(&kept.tin).cloned())?
            };
            listed(all, query, stamp.finish(), all.on.contains(&account), mine)
        }
        ("DELETE", None) => {
            all.on.remove(&account);
            let mut deleted = 0;
            for ((owner, _), kept) in &mut all.kept {
                if *owner == account && kept.content.is_ok() {
                    deleted += 1;
                    all.changes += 1;
                    (kept.content, kept.version, kept.change) =
                        (Err(true), kept.version + 1, all.changes);
                }
            }
            Ok(json_response(200, json!({"deleted": deleted})))
        }
        ("GET", Some(id)) => {
            let kept = all.kept.get(&(account, id.clone())).ok_or_else(not_found)?;
            Ok(json_response(
                200,
                json!({"return": kept.json(&id, &row(kept), true)}),
            ))
        }
        ("PUT", Some(id)) => save(state, account, id, &r.body),
        ("DELETE", Some(id)) => {
            let version = query
                .get("version")
                .and_then(|version| version.parse::<i64>().ok());
            let version = version.ok_or_else(|| bad("bad_request", "Say which version."))?;
            let kept = all
                .kept
                .get_mut(&(account, id.clone()))
                .ok_or_else(not_found)?;
            if kept.content.is_ok() && kept.version != version {
                return Err(changed(Some(kept.json(&id, &row(kept), true))));
            }
            if kept.content != Err(false) {
                all.changes += 1;
                (kept.content, kept.version, kept.change) =
                    (Err(false), kept.version + 1, all.changes);
            }
            Ok(json_response(
                200,
                json!({"return": kept.json(&id, &row(kept), false)}),
            ))
        }
        _ => Err(api_error(405, "method_not_allowed", "Not here.")),
    }
}

/// The filings of `account` for the owner of a TIN shared with it for filing, each with that owner and the TIN.
fn for_an_owner(state: &State, account: &str) -> Vec<(Value, String, (String, String))> {
    (state.filings.iter().flatten())
        .filter(|(filer, filing)| filer == account && filing["by"] == "you")
        .filter_map(|(_, filing)| {
            let row = (state.claims.iter())
                .find(|claim| claim.account == account && filing["tax_profile_id"] == claim.id)?;
            let share = state.shares.iter().find(|share| {
                share.grantee_account == account
                    && share.role == "file"
                    && (&share.root, &share.branch) == (&row.root, &row.branch)
            })?;
            let tin = (row.root.clone(), row.branch.clone());
            Some((filing.clone(), share.owner_account.clone(), tin))
        })
        .collect()
}

fn arrived(filing: &Value) -> bool {
    filing["state"] == "filed" || filing["state"] == "confirmed"
}

/// `GET /api/filings/to-hand-over`, all on one page.
pub(super) fn to_hand_over(r: &Request, state: &mut State) -> Response {
    let (_, account, _) = match confirmation_account(r, state) {
        Ok(signed_in) => signed_in,
        Err(refused) => return refused,
    };
    state.returns.hand_over_reads += 1;
    if state.filings.is_none() || !state.options.returns_online {
        return not_found();
    }
    let given = |owner: &String, filing: &Value| {
        let id = filing["id"].as_str().unwrap_or_default().to_owned();
        state.returns.kept.contains_key(&(owner.clone(), id))
    };
    let waiting: Vec<Value> = (for_an_owner(state, &account).into_iter())
        .filter(|(filing, owner, _)| {
            arrived(filing) && state.returns.on.contains(owner) && !given(owner, filing)
        })
        .map(|(filing, ..)| filing)
        .collect();
    json_response(
        200,
        json!({"filings": waiting, "next": null, "more": false}),
    )
}

/// `PUT /api/filings/{id}/return`. An entry of the record says in `sent_file` and `sent_as` what was sent, and under
/// which name.
pub(super) fn give(r: &Request, state: &mut State, path: &str) -> Response {
    given(r, state, path).unwrap_or_else(|refused| refused)
}

fn given(r: &Request, state: &mut State, path: &str) -> Result<Response, Response> {
    let (_, account, _) = confirmation_account(r, state)?;
    let limits = state.options.returns_limits;
    if let Some(refused) = per_sign_in(&mut state.returns.saves, &account, limits.saves, HOUR) {
        return Err(refused);
    }
    let id = path
        .strip_prefix("/api/filings/")
        .and_then(|rest| rest.strip_suffix("/return"))
        .ok_or_else(not_found)?;
    let asked: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    if asked.as_object().is_none_or(|asked| asked.len() != 1) {
        return Err(bad("bad_request", "Send content alone."));
    }
    let mut content = asked["content"].clone();
    check(&content, "filed")?;
    let (filing, owner, tin) = (for_an_owner(state, &account).into_iter())
        .find(|(filing, ..)| filing["id"] == id)
        .ok_or_else(not_found)?;
    let done = json_response(200, json!({"handed_over": true}));
    let key = (owner.clone(), id.to_owned());
    if state.returns.kept.contains_key(&key) {
        return Ok(done);
    }
    if !arrived(&filing) {
        let message = "Only a return that went to the BIR is handed over.";
        return Err(api_error(409, "not_filed", message));
    }
    let name = filing["sent_as"].as_str().unwrap_or_default();
    let file = content["filed"]["submitted_payload"].clone();
    let (Some(named), true) = (
        bir_submit::client::FileName::parse(name),
        file == filing["sent_file"],
    ) else {
        let message = "This is not the return that was sent with this filing.";
        return Err(api_error(409, "not_what_was_sent", message));
    };
    if !state.returns.on.contains(&owner) {
        let message = "The owner of this TIN takes no returns online now.";
        return Err(api_error(403, "owner_takes_none", message));
    }
    content["filed"] = json!({"submitted_payload": file, "submission_filename": name});
    let all = &mut state.returns;
    all.changes += 1;
    let kept = Kept {
        tin,
        form: named.form,
        period: named.period,
        state: "filed".into(),
        version: 1,
        content: Ok(content),
        change: all.changes,
        changed_at: unix_now(),
        handed_over: true,
    };
    all.kept.insert(key, kept);
    Ok(done)
}

fn changed(current: Option<Value>) -> Response {
    let message = "This return changed on another device. Read it again before saving.";
    with(409, "version_conflict", message, "current", json!(current))
}

fn save(state: &mut State, account: String, id: String, body: &[u8]) -> Result<Response, Response> {
    let limits = state.options.returns_limits;
    if let Some(refused) = per_sign_in(&mut state.returns.saves, &account, limits.saves, HOUR) {
        return Err(refused);
    }
    let asked: Map<String, Value> = serde_json::from_slice(body).unwrap_or_default();
    let names = [
        "content",
        "form",
        "period",
        "state",
        "tax_profile_id",
        "version",
    ];
    let text = |name: &str| asked.get(name).and_then(Value::as_str);
    let (true, Some(profile_id), Some(form), Some(period), Some(kept_state), Some(version)) = (
        names.iter().all(|name| asked.contains_key(*name)) && asked.len() == names.len(),
        text("tax_profile_id"),
        text("form"),
        text("period"),
        text("state"),
        asked.get("version").and_then(Value::as_i64),
    ) else {
        return Err(bad(
            "bad_request",
            "Send tax_profile_id, form, period, state, version and content.",
        ));
    };
    if KeptState::from_wire(kept_state).is_none() {
        return Err(bad("bad_state", "state must be draft, queued or filed"));
    }
    let plain = |text: &str, most: usize, more: &str| {
        !text.is_empty()
            && text.len() <= most
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || more.contains(c))
    };
    if !plain(form, 20, "")
        || !form.starts_with(|c: char| c.is_ascii_digit())
        || !plain(period, 60, "_-")
    {
        return Err(bad("bad_return", "form or period is not valid"));
    }
    if version < 0 {
        return Err(bad(
            "bad_version",
            "version must be a whole number from 0 up",
        ));
    }
    let content = &asked["content"];
    check(content, kept_state)?;
    if !state.returns.on.contains(&account) {
        return Err(api_error(
            403,
            "returns_not_on",
            "Returns are kept online once you turn that on.",
        ));
    }
    let claim = state
        .claims
        .iter()
        .find(|claim| claim.account == account && claim.id == profile_id);
    let claim = claim.ok_or_else(not_found)?;
    let tin = (claim.root.clone(), claim.branch.clone());
    if !is_verified(state, claim) {
        return Err(api_error(
            403,
            "tin_not_verified",
            "Returns are kept online once their TIN is verified.",
        ));
    }
    let all = &mut state.returns;
    let key = (account.clone(), id.clone());
    let stored = all.kept.get(&key);
    if stored.is_some_and(|kept| kept.tin != tin || family(&kept.form) != family(form)) {
        return Err(api_error(
            409,
            "another_return",
            "A saved return keeps its TIN and form; save this one as new.",
        ));
    }
    if stored.is_none() && version > 0 {
        return Err(api_error(
            409,
            "not_stored",
            "This return is not kept online any more.",
        ));
    }
    if stored.map_or(0, |kept| kept.version) != version {
        return Err(changed(stored.map(|kept| kept.json(&id, profile_id, true))));
    }
    let others = || {
        (all.kept.iter())
            .filter(|((owner, other), _)| *owner == account && *other != id)
            .filter_map(|((_, other), kept)| Some((other, kept, kept.content.as_ref().ok()?)))
    };
    if others().filter(|(_, kept, _)| kept.tin == tin).count() >= limits.count {
        return Err(api_error(
            409,
            "too_many_returns",
            "This TIN has as many returns as Buwiz keeps online.",
        ));
    }
    let size = |content: &Value| content.to_string().len();
    if others().map(|(.., other)| size(other)).sum::<usize>() + size(content) > limits.bytes {
        return Err(api_error(
            409,
            "storage_full",
            "This account keeps as much online as Buwiz allows.",
        ));
    }
    let same: Vec<String> = others()
        .filter(|(_, kept, _)| {
            kept.tin == tin
                && family(&kept.form) == family(form)
                && without_amendment(&kept.period) == without_amendment(period)
        })
        .map(|(other, ..)| other.clone())
        .collect();
    let handed_over = all.kept.get(&key).is_some_and(|kept| kept.handed_over);
    all.changes += 1;
    let kept = Kept {
        tin,
        form: form.to_owned(),
        period: period.to_owned(),
        state: kept_state.to_owned(),
        version: version + 1,
        content: Ok(content.clone()),
        change: all.changes,
        changed_at: unix_now(),
        handed_over,
    };
    let answer = json!({"return": kept.json(&id, profile_id, false), "same_return": same});
    all.kept.insert(key, kept);
    Ok(json_response(200, answer))
}

/// What a return may hold: `record` and `form`, `filed` once it is, and no field of a device anywhere.
fn check(content: &Value, state: &str) -> Result<(), Response> {
    if content.to_string().len() > MAX_BYTES {
        let message = "This return is too large to keep online.";
        return Err(with(
            413,
            "return_too_large",
            message,
            "limit",
            json!(MAX_BYTES),
        ));
    }
    let shape = || {
        bad(
            "bad_request",
            "content must hold record and form, and filed once filed.",
        )
    };
    let parts = content.as_object().ok_or_else(shape)?;
    let part = |name: &str| parts.get(name).and_then(Value::as_object);
    let (Some(record), Some(form)) = (part("record"), part("form")) else {
        return Err(shape());
    };
    let filed = part("filed");
    let known = |name: &String| ["record", "form", "filed"].contains(&name.as_str());
    let stray = (parts.keys()).find(|name| !known(name)).cloned();
    let unknown = |part: &str, fields: &Map<String, Value>, names: &[&str]| {
        let stray = fields.keys().find(|name| !names.contains(&name.as_str()));
        stray.map(|name| format!("{part}.{name}"))
    };
    let no_box = || {
        let name = form.keys().find(|name| {
            ROW_FIELDS
                .iter()
                .chain(&FILED_FIELDS)
                .any(|other| name == other)
        });
        name.map(|name| format!("form.{name}"))
    };
    let of_a_device = || {
        let within = [
            ("record", Some(record)),
            ("form", Some(form)),
            ("filed", filed),
        ];
        within
            .into_iter()
            .find_map(|(part, fields)| Some(format!("{part}.{}", device_name(fields?)?)))
    };
    let field = stray
        .or_else(|| (parts.contains_key("filed") && state != "filed").then(|| "filed".to_owned()))
        .or_else(|| unknown("record", record, &RECORD_FIELDS))
        .or_else(|| unknown("filed", filed?, &[&FILED_FIELDS[..], &["paid"]].concat()))
        .or_else(no_box)
        .or_else(of_a_device);
    if let Some(field) = field {
        let message = "This belongs to one device and is not kept online.";
        return Err(with(400, "device_field", message, "field", json!(field)));
    }
    let paid = filed.and_then(|filed| filed.get("paid"));
    let marked = |paid: &Value| {
        let mark = serde_json::from_value::<PaidMark>(paid.clone());
        mark.is_ok_and(|mark| (1..=40).contains(&mark.changed_at.len()))
    };
    match paid {
        Some(paid) if !marked(paid) => {
            Err(bad("bad_paid", "filed.paid must hold paid and changed_at."))
        }
        _ => Ok(()),
    }
}

fn device_name(fields: &Map<String, Value>) -> Option<String> {
    fields.iter().find_map(|(name, value)| match value {
        _ if DEVICE_FIELDS.contains(&name.as_str()) => Some(name.clone()),
        Value::Object(fields) => device_name(fields),
        Value::Array(items) => items
            .iter()
            .filter_map(Value::as_object)
            .find_map(device_name),
        _ => None,
    })
}

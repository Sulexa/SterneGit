mod finish;

pub(crate) use finish::{Finish, FinishPlan, Step};

use crate::git::MergeMode;

pub(crate) const MAIN_KEY: &str = "gitflow.branch.master";
pub(crate) const DEVELOP_KEY: &str = "gitflow.branch.develop";
const PREFIX_KEYS: &str = "gitflow.prefix.";
const TAG_PREFIX_KEY: &str = "gitflow.prefix.versiontag";
pub(crate) const OWN_SECTION: &str = "sternegit-flow";
const SAVED_MERGE_COMMIT: &str = "merge-commit";
const MAIN_ROLE: &str = "main";
const DEVELOP_ROLE: &str = "develop";
const FROM_A_TAG: &str = "tag";
const DEFAULT_MAIN: &str = "main";
const DEFAULT_DEVELOP: &str = "develop";
const DEFAULT_TAG_PREFIX: &str = "v";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Main,
    Develop,
    Tag,
    Branch(String),
}

impl Place {
    fn saved(&self) -> String {
        match self {
            Place::Main => MAIN_ROLE.to_owned(),
            Place::Develop => DEVELOP_ROLE.to_owned(),
            Place::Tag => FROM_A_TAG.to_owned(),
            Place::Branch(name) => name.clone(),
        }
    }

    fn read(saved: &str) -> Self {
        match saved.trim() {
            MAIN_ROLE => Place::Main,
            DEVELOP_ROLE => Place::Develop,
            FROM_A_TAG => Place::Tag,
            name => Place::Branch(name.to_owned()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) place: Place,
    pub(crate) mode: MergeMode,
}

impl Target {
    fn merge_commit(place: Place) -> Self {
        Self {
            place,
            mode: MergeMode::MergeCommit,
        }
    }

    fn saved(&self) -> String {
        format!("{}:{}", self.place.saved(), saved_mode(self.mode))
    }

    fn read(saved: &str) -> Option<Self> {
        let saved = saved.trim();
        if saved.is_empty() {
            return None;
        }
        let (place, mode) = match saved.rsplit_once(':') {
            Some((place, mode)) => (place, read_mode(mode).unwrap_or(MergeMode::MergeCommit)),
            None => (saved, MergeMode::MergeCommit),
        };
        Some(Self {
            place: Place::read(place),
            mode,
        })
    }
}

pub(super) fn saved_mode(mode: MergeMode) -> &'static str {
    match mode {
        MergeMode::FastForwardIfPossible => "ff",
        MergeMode::MergeCommit => SAVED_MERGE_COMMIT,
        MergeMode::FastForwardOnly => "ff-only",
        MergeMode::Squash => "squash",
        MergeMode::RebaseThenFastForward => "rebase-ff",
    }
}

pub(super) fn read_mode(saved: &str) -> Option<MergeMode> {
    MergeMode::KEEPING_COMMITS
        .into_iter()
        .chain(MergeMode::MAKING_COMMITS)
        .find(|mode| saved_mode(*mode).eq_ignore_ascii_case(saved.trim()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Kind {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) prefix: String,
    pub(crate) from: Place,
    pub(crate) into: Vec<Target>,
    pub(crate) tag: bool,
    pub(crate) open_first: Option<String>,
    pub(crate) delete: bool,
    pub(crate) push: bool,
}

impl Kind {
    pub(crate) fn is_preset(&self) -> bool {
        preset_kind(&self.id).is_some()
    }

    pub(crate) fn may_open_first(&self) -> Option<String> {
        self.open_first
            .clone()
            .or_else(|| preset_kind(&self.id).and_then(|preset| preset.open_first))
    }

    pub(crate) fn custom(id: String, name: String, prefix: String) -> Self {
        Self {
            id,
            name,
            prefix,
            from: Place::Develop,
            into: Vec::new(),
            tag: false,
            open_first: None,
            delete: true,
            push: true,
        }
    }

    fn own_entries(&self, preset: Option<&Kind>) -> Vec<(String, String)> {
        let key = |name: &str| format!("{OWN_SECTION}.{}.{name}", self.id);
        let blank = Kind::custom(self.id.clone(), String::new(), String::new());
        let like = preset.unwrap_or(&blank);
        let mut entries = Vec::new();
        if preset.is_none() || self.name != like.name {
            entries.push((key("name"), self.name.clone()));
        }
        if preset.is_none() {
            entries.push((key("prefix"), self.prefix.clone()));
        }
        if self.from != like.from {
            entries.push((key("from"), self.from.saved()));
        }
        if self.into != like.into {
            match self.into.is_empty() {
                true => entries.push((key("into"), String::new())),
                false => entries.extend(self.into.iter().map(|target| (key("into"), target.saved()))),
            }
        }
        if self.tag != like.tag {
            entries.push((key("tag"), self.tag.to_string()));
        }
        if self.open_first != like.open_first {
            entries.push((key("openFirst"), self.open_first.clone().unwrap_or_default()));
        }
        if self.delete != like.delete {
            entries.push((key("delete"), self.delete.to_string()));
        }
        if self.push != like.push {
            entries.push((key("push"), self.push.to_string()));
        }
        entries
    }
}

const PRESET_IDS: [&str; 3] = ["feature", "release", "hotfix"];

fn preset_kind(id: &str) -> Option<Kind> {
    let kind = |name: &str, from: Place, into: Vec<Target>, tag: bool, open_first: Option<&str>| Kind {
        id: id.to_owned(),
        name: name.to_owned(),
        prefix: format!("{id}/"),
        from,
        into,
        tag,
        open_first: open_first.map(str::to_owned),
        delete: true,
        push: true,
    };
    Some(match id {
        "feature" => kind("Feature", Place::Develop, vec![Target::merge_commit(Place::Develop)], false, None),
        "release" => kind(
            "Release",
            Place::Develop,
            vec![Target::merge_commit(Place::Main), Target::merge_commit(Place::Develop)],
            true,
            None,
        ),
        "hotfix" => kind(
            "Hotfix",
            Place::Main,
            vec![Target::merge_commit(Place::Main), Target::merge_commit(Place::Develop)],
            true,
            Some("release"),
        ),
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Flow {
    pub(crate) main: String,
    pub(crate) develop: String,
    pub(crate) tag_prefix: String,
    pub(crate) kinds: Vec<Kind>,
}

impl Flow {
    pub(crate) fn preset(main: Option<&str>) -> Self {
        Self {
            main: main.unwrap_or(DEFAULT_MAIN).to_owned(),
            develop: DEFAULT_DEVELOP.to_owned(),
            tag_prefix: DEFAULT_TAG_PREFIX.to_owned(),
            kinds: PRESET_IDS.into_iter().filter_map(preset_kind).collect(),
        }
    }

    pub(crate) fn from_config(entries: &[(String, String)]) -> Option<Self> {
        let value = |key: &str| {
            entries
                .iter()
                .rev()
                .find(|(name, _)| name.eq_ignore_ascii_case(key))
                .map(|(_, value)| value.trim().to_owned())
        };
        let develop = value(DEVELOP_KEY).filter(|develop| !develop.is_empty())?;
        let mut kinds: Vec<Kind> = PRESET_IDS
            .into_iter()
            .filter_map(preset_kind)
            .map(|mut kind| {
                if let Some(prefix) = value(&format!("{PREFIX_KEYS}{}", kind.id)) {
                    kind.prefix = prefix;
                }
                kind
            })
            .collect();
        let mut fresh_targets: Vec<String> = Vec::new();
        for (key, saved) in entries {
            let Some((id, field)) = own_key(key) else {
                continue;
            };
            let at = match kinds.iter().position(|kind| kind.id == id) {
                Some(at) => at,
                None => {
                    kinds.push(Kind::custom(id.to_owned(), title(id), String::new()));
                    kinds.len() - 1
                }
            };
            let kind = &mut kinds[at];
            match field.to_ascii_lowercase().as_str() {
                "name" => kind.name = saved.trim().to_owned(),
                "prefix" if !kind.is_preset() => kind.prefix = saved.trim().to_owned(),
                "from" => kind.from = Place::read(saved),
                "into" => {
                    if !fresh_targets.iter().any(|done| done == id) {
                        kind.into.clear();
                        fresh_targets.push(id.to_owned());
                    }
                    kind.into.extend(Target::read(saved));
                }
                "tag" => kind.tag = saved.trim().eq_ignore_ascii_case("true"),
                "openfirst" => kind.open_first = Some(saved.trim().to_owned()).filter(|id| !id.is_empty()),
                "delete" => kind.delete = !saved.trim().eq_ignore_ascii_case("false"),
                "push" => kind.push = !saved.trim().eq_ignore_ascii_case("false"),
                _ => {}
            }
        }
        kinds.retain(|kind| !kind.prefix.is_empty());
        Some(Self {
            main: value(MAIN_KEY).filter(|main| !main.is_empty()).unwrap_or_else(|| DEFAULT_MAIN.to_owned()),
            develop,
            tag_prefix: value(TAG_PREFIX_KEY).unwrap_or_default(),
            kinds,
        })
    }

    pub(crate) fn entries(&self) -> Vec<(String, String)> {
        let mut entries = vec![
            (MAIN_KEY.to_owned(), self.main.clone()),
            (DEVELOP_KEY.to_owned(), self.develop.clone()),
            (TAG_PREFIX_KEY.to_owned(), self.tag_prefix.clone()),
        ];
        for kind in &self.kinds {
            let preset = preset_kind(&kind.id);
            if preset.is_some() {
                entries.push((format!("{PREFIX_KEYS}{}", kind.id), kind.prefix.clone()));
            }
            entries.extend(kind.own_entries(preset.as_ref()));
        }
        entries
    }

    pub(crate) fn kind_of(&self, branch: &str) -> Option<usize> {
        (0..self.kinds.len())
            .filter(|&ix| {
                let prefix = &self.kinds[ix].prefix;
                branch.len() > prefix.len() && branch.starts_with(prefix.as_str())
            })
            .max_by_key(|&ix| self.kinds[ix].prefix.len())
    }

    pub(crate) fn finishes(&self, branch: &str) -> Option<&Kind> {
        self.kind_of(branch)
            .map(|ix| &self.kinds[ix])
            .filter(|kind| !kind.into.is_empty())
    }

    pub(crate) fn tag_for(&self, kind: &Kind, branch: &str) -> Option<(String, String)> {
        let suffix = branch.strip_prefix(kind.prefix.as_str())?;
        kind.tag
            .then(|| (format!("{}{suffix}", self.tag_prefix), format!("{} {suffix}", kind.name)))
    }

    pub(crate) fn targets(&self, kind: &Kind, branches: &[&str]) -> Vec<(String, MergeMode, Option<String>)> {
        let open = kind.open_first.as_ref().and_then(|id| {
            let other = self.kinds.iter().find(|other| &other.id == id)?;
            let mut open = branches
                .iter()
                .filter(|branch| branch.len() > other.prefix.len() && branch.starts_with(other.prefix.as_str()));
            match (open.next(), open.next()) {
                (Some(only), None) => Some((*only).to_owned()),
                _ => None,
            }
        });
        kind.into
            .iter()
            .filter_map(|target| {
                let branch = self.branch_at(&target.place)?;
                Some(match (&target.place, &open) {
                    (Place::Develop, Some(release)) => (release.clone(), target.mode, Some(branch)),
                    _ => (branch, target.mode, None),
                })
            })
            .collect()
    }

    pub(crate) fn base(&self, kind: &Kind) -> Option<String> {
        self.branch_at(&kind.from)
    }

    fn branch_at(&self, place: &Place) -> Option<String> {
        match place {
            Place::Main => Some(self.main.clone()),
            Place::Develop => Some(self.develop.clone()),
            Place::Tag => None,
            Place::Branch(name) => Some(name.clone()),
        }
    }

    pub(crate) fn problem(&self) -> Option<String> {
        if self.main.trim().is_empty() || self.develop.trim().is_empty() {
            return Some("Pick a main and a develop branch.".to_owned());
        }
        if self.main == self.develop {
            return Some("Main and develop must be two different branches.".to_owned());
        }
        for (ix, kind) in self.kinds.iter().enumerate() {
            if kind.name.trim().is_empty() {
                return Some("Every kind needs a name.".to_owned());
            }
            if kind.prefix.trim().is_empty() {
                return Some(format!("{} needs a prefix.", kind.name));
            }
            let clash = self.kinds[..ix].iter().find(|other| {
                other.prefix.starts_with(&kind.prefix) || kind.prefix.starts_with(&other.prefix)
            });
            if let Some(other) = clash {
                return Some(format!("{} and {} have overlapping prefixes.", other.name, kind.name));
            }
        }
        None
    }

    pub(crate) fn fresh_id(&self, name: &str) -> String {
        let base: String = name
            .trim()
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .trim_matches('-')
            .to_owned();
        let base = if base.is_empty() { "kind".to_owned() } else { base };
        let taken = |id: &str| self.kinds.iter().any(|kind| kind.id == id) || preset_kind(id).is_some();
        if !taken(&base) {
            return base;
        }
        (2..)
            .map(|n| format!("{base}-{n}"))
            .find(|id| !taken(id))
            .unwrap_or(base)
    }
}

fn own_key(key: &str) -> Option<(&str, &str)> {
    let rest = key
        .get(..OWN_SECTION.len() + 1)
        .filter(|head| head.eq_ignore_ascii_case(&format!("{OWN_SECTION}.")))
        .map(|_| &key[OWN_SECTION.len() + 1..])?;
    rest.rsplit_once('.')
}

pub(crate) fn own_sections(entries: &[(String, String)]) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for (key, _) in entries {
        if let Some((id, _)) = own_key(key)
            && !ids.iter().any(|known| known == id)
        {
            ids.push(id.to_owned());
        }
    }
    ids
}

pub(crate) fn config_lines(listed: &str) -> Vec<(String, String)> {
    listed
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| match line.split_once(' ') {
            Some((key, value)) => (key.to_owned(), value.to_owned()),
            None => (line.to_owned(), String::new()),
        })
        .collect()
}

fn title(id: &str) -> String {
    let mut chars = id.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{Flow, Kind, Place, Target, config_lines, own_sections};
    use crate::git::MergeMode;

    fn entries(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn a_branch_belongs_to_the_kind_with_the_longest_matching_prefix() {
        let mut flow = Flow::preset(None);
        flow.kinds.push(Kind::custom("ui".to_owned(), "UI".to_owned(), "feature/ui/".to_owned()));
        assert_eq!(flow.kind_of("feature/login"), Some(0));
        assert_eq!(flow.kind_of("feature/ui/menu"), Some(3));
        assert_eq!(flow.kind_of("feature/"), None);
        assert_eq!(flow.kind_of("main"), None);
        assert!(flow.finishes("feature/ui/menu").is_none());
        assert_eq!(flow.finishes("hotfix/1.0.1").map(|kind| kind.id.as_str()), Some("hotfix"));
    }

    #[test]
    fn a_release_is_tagged_with_the_prefix_and_its_suffix() {
        let flow = Flow::preset(None);
        assert_eq!(
            flow.tag_for(&flow.kinds[1], "release/1.4.0"),
            Some(("v1.4.0".to_owned(), "Release 1.4.0".to_owned()))
        );
        assert_eq!(flow.tag_for(&flow.kinds[0], "feature/x"), None);
    }

    #[test]
    fn a_hotfix_goes_into_the_one_open_release_instead_of_develop() {
        let flow = Flow::preset(Some("main"));
        let hotfix = &flow.kinds[2];
        let into = |branches: &[&str]| -> Vec<(String, Option<String>)> {
            flow.targets(hotfix, branches).into_iter().map(|(branch, _, instead)| (branch, instead)).collect()
        };
        assert_eq!(into(&["main", "develop"]), [("main".to_owned(), None), ("develop".to_owned(), None)]);
        assert_eq!(
            into(&["main", "develop", "release/2.0"]),
            [("main".to_owned(), None), ("release/2.0".to_owned(), Some("develop".to_owned()))]
        );
        assert_eq!(into(&["release/2.0", "release/2.1"])[1], ("develop".to_owned(), None));
    }

    #[test]
    fn the_last_delete_and_push_choices_are_kept_per_kind() {
        let mut flow = Flow::preset(None);
        flow.kinds[0].push = false;
        flow.kinds[1].delete = false;
        assert_eq!(Flow::from_config(&flow.entries()), Some(flow));
    }

    #[test]
    fn no_develop_branch_means_no_flow() {
        assert_eq!(Flow::from_config(&entries(&[("gitflow.branch.master", "main")])), None);
        assert_eq!(Flow::from_config(&[]), None);
    }

    #[test]
    fn a_repository_set_up_elsewhere_reads_as_the_git_flow_preset_with_its_prefixes() {
        let flow = Flow::from_config(&entries(&[
            ("gitflow.branch.master", "master"),
            ("gitflow.branch.develop", "dev"),
            ("gitflow.prefix.feature", "feat/"),
            ("gitflow.prefix.release", "release/"),
            ("gitflow.prefix.hotfix", "hotfix/"),
            ("gitflow.prefix.support", "support/"),
            ("gitflow.prefix.versiontag", ""),
        ]))
        .expect("a flow");
        assert_eq!((flow.main.as_str(), flow.develop.as_str(), flow.tag_prefix.as_str()), ("master", "dev", ""));
        let kinds: Vec<(&str, &str)> = flow.kinds.iter().map(|kind| (kind.name.as_str(), kind.prefix.as_str())).collect();
        assert_eq!(kinds, [("Feature", "feat/"), ("Release", "release/"), ("Hotfix", "hotfix/")]);
        assert_eq!(flow.kinds[2].open_first.as_deref(), Some("release"));
        assert_eq!(flow.kinds[1].into, [Target::merge_commit(Place::Main), Target::merge_commit(Place::Develop)]);
    }

    #[test]
    fn the_preset_saves_only_the_gitflow_keys() {
        let saved = Flow::preset(Some("main")).entries();
        assert!(saved.iter().all(|(key, _)| key.starts_with("gitflow.")), "{saved:?}");
        assert_eq!(Flow::from_config(&saved), Some(Flow::preset(Some("main"))));
    }

    #[test]
    fn changes_and_added_kinds_round_trip_through_the_saved_keys() {
        let mut flow = Flow::preset(Some("trunk"));
        flow.develop = "next".to_owned();
        flow.kinds[0].into[0].mode = MergeMode::Squash;
        flow.kinds[2].open_first = None;
        flow.kinds[1].tag = false;
        let mut support = Kind::custom("support".to_owned(), "Support".to_owned(), "support/".to_owned());
        support.from = Place::Tag;
        flow.kinds.push(support);
        let mut docs = Kind::custom("docs".to_owned(), "Docs".to_owned(), "docs/".to_owned());
        docs.into = vec![
            Target { place: Place::Branch("site".to_owned()), mode: MergeMode::FastForwardOnly },
            Target::merge_commit(Place::Develop),
        ];
        flow.kinds.push(docs);
        let saved = flow.entries();
        assert_eq!(Flow::from_config(&saved), Some(flow));
        assert_eq!(own_sections(&saved), ["feature", "release", "hotfix", "support", "docs"]);
    }

    #[test]
    fn an_added_kind_left_as_it_starts_saves_only_its_name_and_prefix() {
        let mut flow = Flow::preset(None);
        flow.kinds.push(Kind::custom("docs".to_owned(), "Docs".to_owned(), "docs/".to_owned()));
        let own: Vec<(String, String)> = flow.entries().into_iter().filter(|(key, _)| key.starts_with("sternegit-flow.")).collect();
        assert_eq!(own, entries(&[("sternegit-flow.docs.name", "Docs"), ("sternegit-flow.docs.prefix", "docs/")]));
        assert_eq!(Flow::from_config(&flow.entries()), Some(flow));
    }

    #[test]
    fn a_preset_kind_left_without_targets_stays_without_them() {
        let mut flow = Flow::preset(None);
        flow.kinds[0].into.clear();
        assert_eq!(Flow::from_config(&flow.entries()), Some(flow));
    }

    #[test]
    fn listed_config_keeps_the_subsection_case_and_values_with_spaces() {
        let listed = "gitflow.branch.develop develop\nsternegit-flow.Docs.name Site docs\nsternegit-flow.Docs.into\n";
        assert_eq!(
            config_lines(listed),
            entries(&[
                ("gitflow.branch.develop", "develop"),
                ("sternegit-flow.Docs.name", "Site docs"),
                ("sternegit-flow.Docs.into", ""),
            ])
        );
    }

    #[test]
    fn overlapping_prefixes_and_a_shared_main_and_develop_are_refused() {
        let mut flow = Flow::preset(None);
        assert_eq!(flow.problem(), None);
        flow.kinds.push(Kind::custom("fix".to_owned(), "Fix".to_owned(), "feature/fix/".to_owned()));
        assert_eq!(flow.problem().as_deref(), Some("Feature and Fix have overlapping prefixes."));
        flow.kinds.pop();
        flow.develop = flow.main.clone();
        assert!(flow.problem().is_some());
    }

    #[test]
    fn a_new_kind_gets_an_id_no_other_kind_has() {
        let flow = Flow::preset(None);
        assert_eq!(flow.fresh_id("Support"), "support");
        assert_eq!(flow.fresh_id("Feature"), "feature-2");
        assert_eq!(flow.fresh_id("  !! "), "kind");
    }
}

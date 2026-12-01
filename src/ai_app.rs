use crate::ai_guides as guides;
const AI_RESUME: &str = "__degauss_ai_guide__";
const AI_PICK_INFO: &str = "Why this game?";
const AI_ASK_AGAIN: &str = "Ask again";
const AI_UNMATCHED: &str = "Unmatched recommendations";
fn ai_unmatched_text(g: &guides::LocalGuide) -> String {
    let mut text = format!(
        "{AI_UNMATCHED} ({})\nNo installed match for:",
        g.unmatched.len()
    );
    for p in &g.unmatched {
        text.push_str(&format!("\n{} · {}", p.system, p.title));
    }
    text
}
fn ai_view_place() -> ViewPlace {
    ViewPlace::Games {
        system: AI_RESUME.into(),
        place: "guides".into(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AiPage {
    Setup,
    Prompts,
    Options,
    Manage,
    Edit,
    Delete,
    SaveKey,
    ClearKey,
    Working,
    Confirm,
    Story,
}
#[derive(Default)]
struct AiBrowser {
    page: Option<AiPage>,
    custom: Vec<(String, String)>,
    selected: usize,
    export: guides::ExportCache,
    guide: Option<guides::LocalGuide>,
    guide_unsaved: bool,
    ready: Option<Box<guides::Ready>>,
    generation: String,
    key_revision: u64,
    web_key_token: Option<String>,
    job: Option<guides::Job>,
    progress: String,
    error: Option<String>,
    cache_warning: Option<String>,
    draft_name: String,
    old_text: Option<String>,
    pending_key: String,
    key_provider: Option<(guides::Provider, u64)>,
    from_settings: bool,
    web_only: bool,
    previous_explore: Option<Box<ExploreBrowser>>,
}
impl AiBrowser {
    fn story_game(&self) -> Option<&guides::LocalGame> {
        self.guide.as_ref()?.games.get(self.selected)
    }
}
impl App {
    fn ai_pick_visible(&self, system: &str, row: &browse::Row) -> bool {
        if self.show_hidden {
            return true;
        }
        if self.settings.hidden.iter().any(|id| id == system) {
            return false;
        }
        let hidden = &self.settings.hidden_paths;
        if hidden.is_empty() {
            return true;
        }
        if hidden.contains(&row_key(row)) {
            return false;
        }
        let path = match &row.kind {
            browse::Kind::Play(browse::Launch::File(path)) => path,
            browse::Kind::Play(browse::Launch::AmigaVision { install, .. }) => install,
            _ => return false,
        };
        // A hidden directory or ZIP folder hides its descendants, but hiding
        // one AmigaVision title must not hide other titles in that installation.
        !hidden
            .iter()
            .filter_map(|k| {
                k.strip_prefix("d:")
                    .or_else(|| k.strip_prefix("a:").filter(|p| !p.contains('|')))
            })
            .any(|p| path.starts_with(p))
    }
    fn ai_related_question(&self) -> Option<String> {
        if self.kiosk_locked
            || !self.settings.ai_enabled.unwrap_or(false)
            || self.in_misterzine_browser()
        {
            return None;
        }
        if let Some(e) = self.explore_selected() {
            guides::similar_question(e.guide_title(), &e.row.kind)
        } else {
            let row = self
                .home_selected_game()
                .map(|(_, r)| r)
                .or_else(|| self.browse_row(self.game_list.selected()))?;
            guides::similar_question(&row.name, &row.kind)
        }
    }
    /// Start from the saved game titles, then distinguish same-titled editions
    /// within this answer. Both interfaces use the same visible picks and order.
    fn ai_answer_view(
        &self,
        games: impl Iterator<Item = guides::LocalGame>,
    ) -> (Vec<(usize, String)>, crate::explore::Catalogue) {
        let mut picks = Vec::new();
        let mut view = crate::explore::Catalogue::ranked_games(games.enumerate().filter_map(
            |(index, game)| {
                if !self.ai_pick_visible(&game.system, &game.row) {
                    return None;
                }
                picks.push((index, game.note));
                let owner = self.all_systems.iter().find(|s| s.def.id == game.system);
                let system_name =
                    owner.map_or_else(|| game.system.clone(), |s| s.name().to_owned());
                Some((
                    game.system,
                    system_name,
                    owner
                        .map(|s| {
                            display_category(
                                s,
                                self.settings.separate_handheld_category.unwrap_or(false),
                            )
                            .to_owned()
                        })
                        .unwrap_or_default(),
                    game.row,
                ))
            },
        ));
        view.present_names_in_order(
            self.game_name_display,
            self.settings.use_mra_filenames.unwrap_or(false),
            false,
        );
        (picks, view)
    }
    fn web_ai_guides(&mut self) -> std::result::Result<JsonValue, WebError> {
        if self.kiosk_locked {
            return Err(web_error("Discover with AI is locked."));
        }
        let provider = self.ai_provider();
        let enabled = self.settings.ai_enabled.unwrap_or(false);
        let configured = !guides::key(self.ai_dir(), provider)
            .map_err(web_error)?
            .is_empty();
        let history_error = if enabled && self.ai.guide.is_none() && self.ai.job.is_none() {
            self.ai_read_last().err()
        } else {
            None
        };
        let saved = guides::prompts(&self.ai_user_file());
        // While polling a job the browser only displays progress or confirmation.
        let guide = if enabled && self.ai.job.is_none() && self.ai.ready.is_none() {
            self.ai.guide.clone().map(|g| {
                let (picks, view) = self.ai_answer_view(g.games.into_iter());
                let items: Vec<_> = picks.into_iter().zip(view.entries).filter_map(|((_, note), e)| {
                    let browse::Kind::Play(launch) = &e.row.kind else { return None; };
                    let id = self.web_register_as("guide-game", crate::home::Target::Game {
                        system: e.system.clone(), launch: launch.clone(),
                    }, Some(e.row.clone()));
                    let favorite = row_target(&e.row).is_some_and(|path| self.favorites.holds(&path));
                    let art = self.web_art(e.row.cover);
                    let system_name = self.all_systems.iter().find(|s| s.def.id == e.system).map(|s| s.name());
                    Some(json!({"id":id,"name":e.row.name,"system":e.system,"system_name":system_name,
                        "favorite":favorite,"genre":e.row.genre,"note":note,"art":art}))
                }).collect();
                json!({"title":g.heading,"intro":g.intro,"games":items,"unmatched":g.unmatched,"ask_again_id":g.asked.map(|q| q.id)})
            })
        } else {
            None
        };
        let revision = self.web_revision();
        let key_revision = self.ai_web_key_revision(&revision).map_err(web_error)?;
        Ok(
            json!({"enabled":enabled,"provider":provider,"configured":configured,"builtins":guides::PROMPTS,"lucky_prompt":guides::LUCKY_PROMPT,"prompts":saved.as_ref().ok(),"prompts_error":saved.as_ref().err(),"busy":self.ai.job.is_some(),"web_controls":self.ai.web_only,"operation_id":(self.ai.job.is_some() || self.ai.ready.is_some()).then_some(&self.ai.generation),"confirm":self.ai.ready.as_ref().map(|_|self.ai_estimate()),"estimate_id":self.ai.ready.as_ref().map(|_|&self.ai.generation),"progress":self.ai.progress,"warnings":self.ai.cache_warning.as_slice(),"error":self.ai.error.as_ref().or(history_error.as_ref()),"unsaved":self.ai.guide_unsaved,"guide":guide,"revision":revision,"key_revision":key_revision}),
        )
    }
    fn ai_provider(&self) -> guides::Provider {
        self.settings.ai_provider.unwrap_or_default()
    }
    fn ai_dir(&self) -> &Path {
        self.settings_path.parent().unwrap_or(Path::new("."))
    }
    fn ai_user_file(&self) -> PathBuf {
        self.settings_path.with_file_name("degauss-user.toml")
    }
    fn ai_guide_file(&self) -> PathBuf {
        self.cache_dir.join("last-ai-guide.json")
    }
    fn ai_read_last(&mut self) -> std::result::Result<(), String> {
        if self.ai.guide_unsaved {
            return Ok(());
        }
        self.ai.guide = None;
        self.ai.guide = guides::last_guide(&self.ai_guide_file())?;
        Ok(())
    }
    fn ai_fail(&mut self, err: String) {
        self.message = Some(err);
        self.dirty = true;
    }
    fn ai_selected_pick(&self) -> Option<usize> {
        self.ai.previous_explore.as_ref()?;
        let entry = self.explore_selected()?;
        self.ai
            .guide
            .as_ref()?
            .games
            .iter()
            .position(|g| g.system == entry.system && g.row.kind == entry.row.kind)
    }
    fn ai_show_results(&mut self, at: usize) {
        self.ai_project_results(at, false);
    }
    fn ai_project_results(&mut self, at: usize, keep_filters: bool) {
        let Some(guide) = self.ai.guide.as_ref() else {
            self.ai_fail("No prompt result is available.".into());
            return;
        };
        let no_picks = guide.games.is_empty().then(|| {
            if guide.unmatched.is_empty() {
                guide.intro.clone()
            } else {
                format!("{}\n\n{}", ai_unmatched_text(guide), guide.intro)
            }
        });
        let (visible, mut view) = self.ai_answer_view(guide.games.iter().cloned());
        let at = visible
            .iter()
            .position(|(id, _)| *id >= at)
            .unwrap_or_else(|| visible.len().saturating_sub(1));
        for (e, (_, note)) in view.entries.iter_mut().zip(visible) {
            e.row.details.desc = note;
        }
        match crate::history::Played::load(&crate::history::path_beside(&self.settings_path)) {
            Ok(marks) => {
                for e in &mut view.entries {
                    if let browse::Kind::Play(launch) = &e.row.kind {
                        e.played = marks.contains(&e.system, launch);
                    }
                }
            }
            Err(error) => view.played_error = Some(error.to_string()),
        }
        if self.ai.previous_explore.is_none() {
            let origin = ExploreOrigin {
                browsing: self.browsing,
                list: self.game_list.clone(),
                filter: self.filter.clone(),
                filters: self.game_filters.clone(),
                last_played: self.last_played_open,
                layout: self.layout,
                position: self.position(),
            };
            let mut prior = std::mem::take(&mut self.explore);
            self.explore.shared = prior.shared.clone();
            self.explore.source_revisions = std::mem::take(&mut prior.source_revisions);
            self.ai.previous_explore = Some(Box::new(prior));
            self.explore.origin = Some(origin);
        }
        self.explore.logos = view
            .entries
            .iter()
            .map(|e| (e.system.clone(), self.load_explore_logo(&e.system)))
            .collect();
        self.explore.catalogue = Some(crate::explore::Snapshot {
            data: std::sync::Arc::new(view),
            rebuilt: false,
        });
        self.explore.active = true;
        if !keep_filters {
            self.explore.query = Default::default();
            self.filter.clear();
        }
        self.last_played_open = false;
        self.browsing = Browsing::Games;
        self.ai.page = None;
        self.screen = Screen::Browse;
        self.resolve_view();
        self.refresh_explore_favourites();
        self.filter_explore(false);
        let at = self
            .explore
            .matches
            .iter()
            .position(|&row| row >= at)
            .unwrap_or_else(|| self.explore.matches.len().saturating_sub(1));
        self.game_list.select(
            at + usize::from(
                self.explore
                    .up_level
                    .as_ref()
                    .is_some_and(|(i, _)| *i <= at),
            ),
        );
        self.touch_selection();
        self.dirty = true;
        if let Some(explanation) = no_picks {
            self.ai_fail(explanation);
        }
    }
    fn ai_leave_results(&mut self) -> bool {
        let Some(mut prior) = self.ai.previous_explore.take() else {
            return false;
        };
        let origin = self.explore.origin.take().expect("guide return position");
        prior.source_revisions = std::mem::take(&mut self.explore.source_revisions);
        self.explore = *prior;
        self.refresh_explore_favourites();
        self.browsing = origin.browsing;
        self.game_list = origin.list;
        self.filter = origin.filter;
        self.game_filters = origin.filters;
        self.last_played_open = origin.last_played;
        self.layout = origin.layout;
        self.resolve_view();
        self.ai_menu(AiPage::Prompts);
        self.touch_selection();
        true
    }
    fn ai_restore_story(&mut self, at: usize) {
        match guides::last_guide(&self.ai_guide_file()) {
            Ok(Some(guide)) if at < guide.games.len() => {
                self.ai.guide = Some(guide);
                self.ai_show_results(at);
            }
            Ok(_) => self.ai_fail("This answer is no longer available.".into()),
            Err(e) => self.ai_fail(e),
        }
    }
    fn ai_open(&mut self, page: AiPage) {
        if self.kiosk_locked {
            return;
        }
        self.ai.from_settings = page == AiPage::Setup;
        if self.ai.job.is_some() || self.ai.ready.is_some() {
            self.ai.web_only = false;
            self.ai_menu(if self.ai.job.is_some() {
                AiPage::Working
            } else {
                AiPage::Confirm
            });
            return;
        }
        self.ai_menu(page);
        if page == AiPage::Prompts {
            if let Err(e) = self.ai_read_last() {
                self.ai_fail(e);
            }
        }
    }
    fn ai_menu(&mut self, page: AiPage) {
        if matches!(page, AiPage::Prompts | AiPage::Manage) {
            match guides::prompts(&self.ai_user_file()) {
                Ok(p) => self.ai.custom = p,
                Err(e) => {
                    self.ai.custom.clear();
                    self.ai_fail(e);
                }
            }
        }
        self.ai.page = Some(page);
        self.screen = Screen::Context;
        let s = |x: &str| x.to_owned();
        self.menu = match page {
            AiPage::Setup => vec![
                format!(
                    "Show on Home: {}",
                    on_off(self.settings.ai_enabled.unwrap_or(false))
                ),
                format!("Provider: {}", self.ai_provider().label()),
                "Set API key".into(),
                "Clear saved key".into(),
            ],
            AiPage::Prompts => [s(guides::LUCKY), s(guides::QUICK), s("Last Prompt")]
                .into_iter()
                .chain(guides::PROMPTS.iter().map(|p| s(p.0)))
                .chain(self.ai.custom.iter().map(|p| p.0.clone()))
                .collect(),
            AiPage::Options => vec![s("Manage custom prompts"), s("AI settings")],
            AiPage::Manage => std::iter::once(s("New prompt"))
                .chain(self.ai.custom.iter().map(|p| p.0.clone()))
                .collect(),
            AiPage::Edit => vec![s("Edit prompt text"), s("Delete prompt")],
            AiPage::Delete => vec![s("Keep prompt"), s("Delete prompt")],
            AiPage::SaveKey => vec![s("Cancel"), s("Save key on this card")],
            AiPage::ClearKey => vec![s("Keep key"), s("Clear key")],
            AiPage::Working => vec![self.ai.progress.clone(), s("Cancel")],
            AiPage::Confirm => vec![s("Back"), s("Read whole catalogue")],
            AiPage::Story => vec![],
        };
        self.menu_list = ListState::new(self.menu.len(), self.geometry.visible);
        self.apply_geometry();
        self.dirty = true;
    }
    fn ai_chrome(&self) -> (String, String) {
        match self.ai.page {
            Some(AiPage::Prompts) => (guides::NAME.into(), "A Select   X Options   B Back".into()),
            Some(AiPage::Options) => (
                "Discover with AI / Options".into(),
                "A Select   B Back".into(),
            ),
            Some(AiPage::Setup) => (
                "Discover with AI / Setup".into(),
                "A Change   B Back".into(),
            ),
            Some(AiPage::SaveKey) => (
                format!(
                    "Save {} key?",
                    self.ai
                        .key_provider
                        .map(|(p, _)| p)
                        .unwrap_or(self.ai_provider())
                        .label()
                ),
                "Anyone with card access can read it.".into(),
            ),
            Some(AiPage::ClearKey) => (
                format!(
                    "Clear {} key?",
                    self.ai
                        .key_provider
                        .map(|(p, _)| p)
                        .unwrap_or(self.ai_provider())
                        .label()
                ),
                "A Select   B Back".into(),
            ),
            Some(AiPage::Confirm) => {
                let mut text = self.ai_estimate();
                if let Some(warning) = &self.ai.cache_warning {
                    text.push('\n');
                    text.push_str(warning);
                }
                ("Whole catalogue?".into(), text)
            }
            Some(AiPage::Working) => (self.ai_provider().label().into(), "B Cancel".into()),
            Some(AiPage::Story) => (
                self.ai
                    .guide
                    .as_ref()
                    .map(|g| g.heading.clone())
                    .unwrap_or_default(),
                "A Play   ←→ Next   B Back".into(),
            ),
            Some(AiPage::Manage | AiPage::Edit | AiPage::Delete) => {
                ("Custom prompts".into(), "A Select   B Back".into())
            }
            _ => (guides::NAME.into(), "A Select   B Back".into()),
        }
    }
    fn ai_estimate(&self) -> String {
        self.ai
            .ready
            .as_ref()
            .map(|r| r.estimate(self.ai_provider()))
            .unwrap_or_default()
    }
    fn ai_story(&mut self, index: usize) {
        self.ai.selected = index;
        let Some(game) = self.ai.story_game() else {
            return;
        };
        if !self.ai_pick_visible(&game.system, &game.row) {
            self.ai_show_results(index);
            return;
        }
        let text = format!(
            "{} · {}\n\n{}\n\n{}",
            game.row.name,
            game.system,
            game.note,
            self.ai.guide.as_ref().unwrap().intro
        );
        self.ai.page = Some(AiPage::Story);
        self.screen = Screen::Information;
        self.ui.set_information_text(text.into());
        self.ui.set_information_offset(0.);
        self.information_scroll_manual = false;
        self.apply_geometry();
        self.touch_selection();
        self.dirty = true;
    }
    fn ai_launch(&mut self, index: usize) -> Option<Outcome> {
        let game = self.ai.guide.as_ref()?.games.get(index)?.clone();
        if !self.ai_pick_visible(&game.system, &game.row) {
            self.ai_show_results(index);
            return None;
        }
        let Some(system) = self.all_systems.iter().find(|s| s.def.id == game.system) else {
            self.ai_fail("This system is no longer installed.".into());
            return None;
        };
        let browse::Kind::Play(launch) = game.row.kind else {
            self.ai_fail("This entry is not playable.".into());
            return None;
        };
        self.launch_game(
            game.row.name,
            launch.clone(),
            system.to_config(),
            Some(game.system),
            launch.clone(),
            launch,
        )
    }
    fn ai_start(&mut self, question: String, web: bool) -> std::result::Result<(), String> {
        self.ai_start_scoped(question, false, web, vec![])
    }
    fn ai_ask_again(
        &mut self,
        expected: Option<&str>,
        web: bool,
    ) -> std::result::Result<(), String> {
        if self.ai.guide.is_none() {
            self.ai_read_last()?;
        }
        let answer = self.ai.guide.as_ref().ok_or("No answer to repeat.")?;
        let asked = answer.asked.as_ref().ok_or(
            "The original question wasn’t saved with this answer. Select the prompt again.",
        )?;
        if expected.is_some_and(|id| id != asked.id) {
            return Err("The answer has changed. Reopen it before asking again.".into());
        }
        let previous = answer
            .games
            .iter()
            .filter_map(|game| match &game.row.kind {
                browse::Kind::Play(_) => Some((
                    guides::public_title(&game.system),
                    guides::public_game_title(&game.row.name, &game.row.kind),
                )),
                _ => None,
            })
            .collect();
        self.ai_start_scoped(asked.question.clone(), true, web, previous)
    }
    fn ai_start_scoped(
        &mut self,
        question: String,
        again: bool,
        web: bool,
        previous: Vec<(String, String)>,
    ) -> std::result::Result<(), String> {
        if self.kiosk_locked || !self.settings.ai_enabled.unwrap_or(false) {
            return Err("Discover with AI is off or locked.".into());
        }
        if self.ai.job.is_some() || self.ai.ready.is_some() {
            return Err("A request is already in progress.".into());
        }
        if web && (self.ai.previous_explore.is_some() || self.ai.page == Some(AiPage::Story)) {
            return Err(
                "Close the answer being read on MiSTer before starting another request.".into(),
            );
        }
        if question.trim().is_empty() || question.chars().count() > guides::PROMPT_TEXT_LIMIT {
            return Err("Choose or enter a prompt of 1–2000 characters.".into());
        }
        let provider = self.ai_provider();
        let key = guides::key(self.ai_dir(), provider)?;
        if key.is_empty() {
            return Err(format!(
                "Set the {} API key in Discover with AI settings.",
                provider.label()
            ));
        }
        let history_error = if self.ai.guide.is_none() {
            self.ai_read_last().err()
        } else {
            None
        };
        // The same token also identifies the finished answer after a restart.
        let generation = crate::web::random_token()?;
        let brief = guides::Brief {
            asked: guides::Asked {
                id: generation.clone(),
                question,
                whole: true,
            },
            again,
            previous,
        };
        self.ai.job = Some(guides::Job::start(
            self.indexed_library_request(false),
            self.explore.shared.clone(),
            self.ai.export.clone(),
            brief,
            provider,
            key,
        )?);
        self.ai.generation = generation;
        self.ai.web_only = web;
        self.ai.cache_warning = None;
        self.ai.error = history_error;
        if let Some(e) = &self.ai.error {
            crate::note(&format!("Discover with AI: {e}"));
        }
        self.ai.progress = "Preparing the request".into();
        if !web {
            self.ai_menu(AiPage::Working);
        }
        Ok(())
    }
    fn ai_confirm(&mut self) -> std::result::Result<(), String> {
        if self.kiosk_locked || !self.settings.ai_enabled.unwrap_or(false) {
            return Err("Discover with AI is off or locked.".into());
        }
        let provider = self.ai_provider();
        let key = guides::key(self.ai_dir(), provider)?;
        if key.is_empty() {
            return Err("The provider key is not set.".into());
        }
        let ready = self.ai.ready.take().ok_or("No catalogue read to confirm")?;
        match guides::Job::confirmed(*ready, provider, key) {
            Ok(job) => self.ai.job = Some(job),
            Err(e) => {
                if !self.ai.web_only {
                    self.ai_return_from_request();
                }
                self.ai.error = Some(e.clone());
                return Err(e);
            }
        }
        self.ai.progress = "Reading whole catalogue".into();
        if !self.ai.web_only {
            self.ai_menu(AiPage::Working);
        }
        Ok(())
    }
    fn ai_cancel(&mut self) {
        if let Some(j) = self.ai.job.take() {
            j.cancel();
        }
        self.ai.ready = None;
        self.ai.error = None;
        self.ai.progress = "Cancelled.".into();
        self.ai.cache_warning = None;
        if !self.ai.web_only {
            self.ai_return_from_request();
        }
    }
    fn ai_return_from_request(&mut self) {
        if self.ai.previous_explore.is_some() {
            self.ai_show_results(self.ai.selected);
        } else {
            self.ai_menu(AiPage::Prompts);
        }
    }
    fn ai_poll(&mut self) {
        while let Some(job) = &self.ai.job {
            let ev = match job.rx.try_recv() {
                Ok(e) => e,
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => guides::Event::Error("The AI request was interrupted.".into()),
            };
            match ev {
                guides::Event::CacheWarning(warning) => {
                    self.ai.cache_warning = Some(warning);
                    self.dirty = true;
                }
                guides::Event::Progress(s) => {
                    self.ai.progress = s;
                    if self.ai.page == Some(AiPage::Working) && !self.menu.is_empty() {
                        self.menu[0].clone_from(&self.ai.progress);
                        self.dirty = true;
                    }
                }
                guides::Event::Confirm(r) => {
                    self.ai.job = None;
                    self.ai.ready = Some(r);
                    if !self.ai.web_only {
                        self.ai_menu(AiPage::Confirm);
                    }
                    return;
                }
                guides::Event::Error(mut e) => {
                    self.ai.job = None;
                    self.ai.error = Some(e.clone());
                    if !self.ai.web_only {
                        self.ai_return_from_request();
                        if let Some(warning) = &self.ai.cache_warning {
                            e.push_str("\n\n");
                            e.push_str(warning);
                        }
                        self.ai_fail(e);
                    }
                    return;
                }
                guides::Event::Done(g) => {
                    self.ai.job = None;
                    self.ai_received(g);
                    if !self.ai.web_only {
                        if let Some(w) = &self.ai.cache_warning {
                            self.message = Some(match self.message.take() {
                                Some(m) => format!("{m}\n\n{w}"),
                                None => w.clone(),
                            });
                        }
                    }
                    return;
                }
            }
        }
    }
    fn ai_received(&mut self, guide: guides::LocalGuide) {
        let result = serde_json::to_vec(&guide)
            .map_err(|_| "Could not encode the answer.".to_owned())
            .and_then(|body| {
                crate::scraper::atomic_write(&self.ai_guide_file(), &body, "last answer")
                    .map_err(|e| e.detail)
            });
        self.ai.guide_unsaved = result.is_err();
        self.ai.guide = Some(guide);
        if result.is_ok() {
            self.ai.error = None;
        }
        if !self.ai.web_only {
            self.ai_show_results(0);
        }
        if let Err(e) = result {
            let error = format!("Answer available until Degauss closes, but not saved: {e}");
            self.ai.error = Some(error.clone());
            if !self.ai.web_only {
                let message = match self.ai.guide.as_ref() {
                    Some(answer) if answer.games.is_empty() => format!(
                        "{}\n\n{error}",
                        self.message.as_deref().unwrap_or(&answer.intro)
                    ),
                    _ => error,
                };
                self.ai_fail(message);
            }
        }
    }
    fn ai_keyboard_action(&mut self, action: Action) -> bool {
        if !matches!(
            self.name_keyboard_purpose,
            NamePurpose::AiKey
                | NamePurpose::AiPromptName
                | NamePurpose::AiPromptText
                | NamePurpose::AiQuickQuestion
        ) {
            return false;
        }
        let k = name_keyboard::keys(self.name_keyboard_page, true)
            .get(self.name_keyboard_list.selected())
            .copied();
        if action == Action::Quit || (action == Action::Accept && k == Some(NameKey::Cancel)) {
            self.name_keyboard_draft.clear();
            if self.name_keyboard_purpose == NamePurpose::AiKey {
                self.ai.key_provider = None;
            }
            self.ai_menu(match self.name_keyboard_purpose {
                NamePurpose::AiKey => AiPage::Setup,
                NamePurpose::AiQuickQuestion => AiPage::Prompts,
                _ => AiPage::Manage,
            });
            return true;
        }
        if action == Action::Accept && k == Some(NameKey::Save) {
            self.finish_name_keyboard();
            return true;
        }
        false
    }
    fn ai_finish_input(&mut self, draft: String) {
        if self.name_keyboard_purpose == NamePurpose::AiQuickQuestion {
            match self.ai_start(draft, false) {
                Ok(()) => self.name_keyboard_draft.clear(),
                Err(error) => self.ai_fail(error),
            }
            return;
        }
        self.name_keyboard_draft.clear();
        match self.name_keyboard_purpose {
            NamePurpose::AiKey => {
                self.ai.pending_key = draft;
                self.ai_menu(AiPage::SaveKey);
            }
            NamePurpose::AiPromptName => {
                if draft.trim().is_empty() {
                    self.ai_menu(AiPage::Manage);
                    return;
                }
                self.ai.draft_name = draft;
                self.ai.old_text = None;
                self.open_name_keyboard(NamePurpose::AiPromptText, String::new());
            }
            NamePurpose::AiPromptText => {
                let res = guides::edit_prompt(
                    &self.ai_user_file(),
                    &self.ai.draft_name,
                    self.ai.old_text.as_deref(),
                    Some(&draft),
                );
                if let Err(e) = res {
                    self.name_keyboard_draft = draft;
                    self.ai_fail(e);
                } else {
                    self.ai_menu(AiPage::Manage);
                }
            }
            _ => {}
        }
    }
    fn ai_input(&mut self, action: Action) -> Option<Option<Outcome>> {
        let page = self.ai.page?;
        if self.screen == Screen::NameKeyboard {
            return None;
        }
        if self.screen != Screen::Context
            && !(self.screen == Screen::Information && page == AiPage::Story)
        {
            return None;
        }
        let at = self.menu_list.selected();
        if page == AiPage::Story {
            match action {
                Action::Accept => return Some(self.ai_launch(self.ai.selected)),
                Action::Quit | Action::Context | Action::Menu => {
                    self.ai.page = None;
                    self.screen = Screen::Browse;
                    self.apply_geometry();
                    self.touch_selection();
                    self.dirty = true;
                }
                Action::Slower | Action::Faster => {
                    let games = &self.ai.guide.as_ref()?.games;
                    let count = games.len();
                    let next = (1..=count)
                        .map(|step| {
                            if action == Action::Slower {
                                (self.ai.selected + count - step) % count
                            } else {
                                (self.ai.selected + step) % count
                            }
                        })
                        .find(|&i| self.ai_pick_visible(&games[i].system, &games[i].row));
                    if let Some(next) = next {
                        self.ai_story(next);
                    } else {
                        self.ai_show_results(0);
                    }
                }
                _ => self.handle_information(action),
            }
            return Some(None);
        }
        if matches!(action, Action::Quit | Action::Menu) {
            match page {
                AiPage::Working | AiPage::Confirm => self.ai_cancel(),
                AiPage::Setup if self.ai.from_settings => {
                    self.ai.page = None;
                    self.open_options_page(OptionsPage::Library);
                }
                AiPage::Setup | AiPage::Manage => self.ai_menu(AiPage::Options),
                AiPage::Options => self.ai_menu(AiPage::Prompts),
                AiPage::Edit | AiPage::Delete => self.ai_menu(AiPage::Manage),
                AiPage::SaveKey | AiPage::ClearKey => {
                    self.ai.pending_key.clear();
                    self.ai.key_provider = None;
                    self.ai_menu(AiPage::Setup);
                }
                _ => {
                    self.ai.page = None;
                    self.screen = Screen::Browse;
                    self.apply_geometry();
                    self.touch_selection();
                    self.dirty = true;
                }
            }
            return Some(None);
        }
        match action {
            Action::Context if page == AiPage::Prompts => self.ai_menu(AiPage::Options),
            Action::Up => {
                self.menu_list.move_items(-1);
            }
            Action::Down => {
                self.menu_list.move_items(1);
            }
            Action::PageUp | Action::Slower => {
                self.menu_list
                    .move_rows(-(self.menu_list.visible() as isize));
            }
            Action::PageDown | Action::Faster => {
                self.menu_list.move_rows(self.menu_list.visible() as isize);
            }
            Action::Home => self.menu_list.select(0),
            Action::End => self.menu_list.select(self.menu.len().saturating_sub(1)),
            Action::Accept => {
                if let Err(e) = self.ai_choose(page, at) {
                    self.ai_fail(e);
                }
            }
            _ => {}
        }
        self.dirty = true;
        Some(None)
    }
    fn ai_choose(&mut self, page: AiPage, at: usize) -> std::result::Result<(), String> {
        if page == AiPage::Setup && at <= 1 {
            self.ai_setup_idle()?;
        }
        match page {
            AiPage::Setup => match at {
                0 => {
                    let on = !self.settings.ai_enabled.unwrap_or(false);
                    let mut next = self.settings.clone();
                    next.ai_enabled = Some(on);
                    let key = crate::home::category_key(guides::HOME_CATEGORY);
                    if on {
                        next.home.hidden.remove(&key);
                    } else {
                        next.home.hidden.insert(key);
                    }
                    next.save(&self.settings_path).map_err(|e| e.to_string())?;
                    self.settings = next;
                    self.rebuild_system_list();
                    self.ai_menu(page);
                }
                1 => {
                    let provider = if self.ai_provider() == guides::Provider::OpenAi {
                        guides::Provider::Claude
                    } else {
                        guides::Provider::OpenAi
                    };
                    let mut next = self.settings.clone();
                    next.ai_provider = Some(provider);
                    next.save(&self.settings_path).map_err(|e| e.to_string())?;
                    self.settings = next;
                    self.ai_menu(page);
                }
                2 => self.open_name_keyboard(NamePurpose::AiKey, String::new()),
                _ => {
                    self.ai.key_provider = Some((self.ai_provider(), self.ai.key_revision));
                    self.ai_menu(AiPage::ClearKey);
                }
            },
            AiPage::Prompts => {
                let base = 3 + guides::PROMPTS.len();
                if at == 0 {
                    self.ai_start(guides::LUCKY_PROMPT.into(), false)?;
                } else if at == 1 {
                    self.open_name_keyboard(NamePurpose::AiQuickQuestion, String::new());
                } else if at == 2 {
                    if self.ai.job.is_some() || self.ai.ready.is_some() {
                        return Err("A new request is in progress.".into());
                    }
                    self.ai_read_last()?;
                    if self.ai.guide.is_some() {
                        self.ai_show_results(0);
                    } else {
                        return Err("No saved prompt result yet.".into());
                    }
                } else if at < base {
                    self.ai_start(guides::PROMPTS[at - 3].1.into(), false)?;
                } else if let Some((_, prompt)) = self.ai.custom.get(at - base) {
                    self.ai_start(prompt.clone(), false)?;
                }
            }
            AiPage::Options => {
                if at == 0 {
                    self.ai_menu(AiPage::Manage);
                } else if at == 1 {
                    self.ai.from_settings = false;
                    self.ai_menu(AiPage::Setup);
                }
            }
            AiPage::Manage => {
                if at == 0 {
                    self.open_name_keyboard(NamePurpose::AiPromptName, String::new());
                } else if let Some((n, q)) = self.ai.custom.get(at - 1) {
                    self.ai.draft_name = n.clone();
                    self.ai.old_text = Some(q.clone());
                    self.ai_menu(AiPage::Edit);
                }
            }
            AiPage::Edit => {
                if at == 0 {
                    self.open_name_keyboard(
                        NamePurpose::AiPromptText,
                        self.ai.old_text.clone().unwrap_or_default(),
                    );
                } else {
                    self.ai_menu(AiPage::Delete);
                }
            }
            AiPage::Delete => {
                if at == 1 {
                    guides::edit_prompt(
                        &self.ai_user_file(),
                        &self.ai.draft_name,
                        self.ai.old_text.as_deref(),
                        None,
                    )?;
                }
                self.ai_menu(AiPage::Manage);
            }
            AiPage::SaveKey => {
                let key = std::mem::take(&mut self.ai.pending_key);
                let provider = self.ai.key_provider.take();
                self.ai_menu(AiPage::Setup);
                if at == 1 {
                    if key.is_empty() {
                        return Err("Enter an API key first.".into());
                    }
                    self.ai_save_key(
                        provider
                            .filter(|(_, rev)| *rev == self.ai.key_revision)
                            .ok_or("Key settings changed. Choose a provider and re-enter its key.")?
                            .0,
                        &key,
                    )?;
                }
            }
            AiPage::ClearKey => {
                let provider = self.ai.key_provider.take();
                self.ai_menu(AiPage::Setup);
                if at == 1 {
                    self.ai_save_key(
                        provider
                            .filter(|(_, rev)| *rev == self.ai.key_revision)
                            .ok_or("Key settings changed. Choose the provider again.")?
                            .0,
                        "",
                    )?;
                }
            }
            AiPage::Confirm => {
                if at == 1 {
                    self.ai_confirm()?;
                } else {
                    self.ai_cancel();
                }
            }
            AiPage::Working => {
                if at == 1 {
                    self.ai_cancel();
                }
            }
            AiPage::Story => {}
        }
        Ok(())
    }
    fn ai_web_key_revision(
        &mut self,
        settings_revision: &str,
    ) -> std::result::Result<String, String> {
        if self.ai.web_key_token.is_none() {
            self.ai.web_key_token = Some(crate::web::random_token()?);
        }
        Ok(web_id(
            "guide-keys",
            &(settings_revision, &self.ai.web_key_token),
        ))
    }
    fn ai_save_key(
        &mut self,
        provider: guides::Provider,
        value: &str,
    ) -> std::result::Result<(), String> {
        self.ai_setup_idle()?;
        let next = self
            .ai
            .key_revision
            .checked_add(1)
            .ok_or("Reopen Degauss before changing keys.")?;
        guides::save_key(self.ai_dir(), provider, value)?;
        self.ai.key_revision = next;
        self.ai.web_key_token = None;
        Ok(())
    }
    fn ai_setup_idle(&self) -> std::result::Result<(), String> {
        if self.web.upload_job.is_some() {
            return Err("Wait for the artwork import to finish.".into());
        }
        if self.ai.job.is_some() || self.ai.ready.is_some() {
            return Err("A request is in progress.".into());
        }
        Ok(())
    }
}

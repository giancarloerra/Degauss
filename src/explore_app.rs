// Explore shares the ordinary renderer and exact-target launch path.

#[derive(Default)]
struct ExploreBrowser {
    active: bool,
    catalogue: Option<crate::explore::Snapshot>,
    shared: crate::explore::SharedCatalogue,
    source_revisions: std::collections::BTreeMap<String,u64>,
    favorite_rows: std::collections::HashMap<usize,crate::explore::Entry>,
    job: Option<crate::explore::Job>,
    query: crate::explore::Query,
    matches: Vec<usize>,
    up_level: Option<(usize, browse::Row)>,
    origin: Option<ExploreOrigin>,
    menu: ExploreMenu,
    choices: Vec<crate::explore::Choice>,
    collection_ids: Vec<String>,
    logos: std::collections::BTreeMap<String, Option<PathBuf>>,
    restore_selection: Option<(Option<String>, usize)>,
    pending_resume: Option<crate::state::State>,
    match_warning: Option<String>,
    shown_save_warning: Option<String>,
    pivots: Vec<(crate::explore::Query, usize)>,
    collection_edits: Vec<crate::explore::CollectionEdit>,
    selection: usize,
    revision: u64,
}

struct ExploreOrigin {
    browsing: Browsing,
    list: ListState,
    filter: String,
    filters: GameFilters,
    last_played: bool,
    layout: Layout,
    position: crate::state::State,
}

#[derive(Default, Clone)]
enum ExploreMenu {
    #[default]
    Actions,
    Fields,
    PlayHistory,
    Values(crate::explore::Facet),
    Collections,
    Collection(String),
}

const SAVE_COLLECTION: &str = "Save Collection";
const UPDATE_COLLECTION: &str = "Update Collection";
const OPEN_COLLECTION: &str = "Saved Collections";
const EXPLORE_COVERAGE: &str = "Indexed Coverage";
const MORE_DEVELOPER: &str = "More by Developer";
const MORE_PUBLISHER: &str = "More by Publisher";
const SAME_GENRE: &str = "Same Genre";

impl App {
    fn shown_row_name<'a>(&self, row: &'a browse::Row) -> std::borrow::Cow<'a, str> {
        if self.explore.active {
            std::borrow::Cow::Borrowed(&row.name)
        } else {
            crate::name_display::row_name(row, self.game_name_display, self.settings.use_mra_filenames.unwrap_or(false))
        }
    }

    fn name_keyboard_controls(&self) -> bool {
        matches!(
            self.name_keyboard_purpose,
            NamePurpose::WebPassword
                | NamePurpose::AiKey | NamePurpose::AiPromptName | NamePurpose::AiPromptText | NamePurpose::AiQuickQuestion
                | NamePurpose::WebPort
                | NamePurpose::SaveView
                | NamePurpose::RenameView(_)
                | NamePurpose::SaveCollection
                | NamePurpose::RenameCollection(_)
                | NamePurpose::HomeFolder
                | NamePurpose::HomeRename(_)
                | NamePurpose::FavoriteName(_)
        )
    }
    fn browse_row(&self, index: usize) -> Option<&browse::Row> {
        if self.explore.active {
            if let Some((at, row)) = &self.explore.up_level {
                if index == *at {
                    return Some(row);
                }
            }
            return self.explore_entry(index).map(|entry| &entry.row);
        }
        self.here.get(index)
    }

    fn browse_count(&self) -> usize {
        if self.explore.active {
            self.explore.matches.len() + usize::from(self.explore.up_level.is_some())
        } else {
            self.here.len()
        }
    }

    fn browse_rows(&self) -> impl Iterator<Item = &browse::Row> {
        (0..self.browse_count()).filter_map(|index| self.browse_row(index))
    }

    fn explore_selected(&self) -> Option<&crate::explore::Entry> {
        if !self.explore.active {
            return None;
        }
        self.explore_entry(self.game_list.selected())
    }

    fn explore_entry(&self, index: usize) -> Option<&crate::explore::Entry> {
        if !self.explore.active {
            return None;
        }
        let up = self.explore.up_level.as_ref().map(|(at, _)| *at);
        if up == Some(index) {
            return None;
        }
        let index = index - usize::from(up.is_some_and(|up| up < index));
        let at = *self.explore.matches.get(index)?;
        self.explore.favorite_rows.get(&at).or_else(|| self.explore.catalogue.as_ref()?.entries.get(at))
            .filter(|entry| self.ai.previous_explore.is_none() || self.ai_pick_visible(&entry.system,&entry.row))
    }

    fn explore_logo(&self, id: &str) -> Option<PathBuf> {
        self.explore.logos.get(id).cloned().flatten()
    }

    fn load_explore_logo(&self, id: &str) -> Option<PathBuf> {
        let system = self.all_systems.iter().find(|system| system.def.id == id)?;
        self.logo_dir
            .as_deref()
            .and_then(|dir| crate::category_images::system_image(dir, id))
            .or_else(|| {
                let category = display_category(
                    system,
                    self.settings.separate_handheld_category.unwrap_or(false),
                );
                let dir = self.logo_dir.as_deref()?;
                (category == "Arcade" && crate::category_images::has_override(dir, category))
                    .then(|| self.category_logo(category))
                    .flatten()
            })
            .or_else(|| system.logo())
    }

    fn open_explore(&mut self, query: Option<crate::explore::Query>) {
        if !self.explore.active {
            self.explore.collection_edits.clear();
            self.explore.origin = Some(ExploreOrigin {
                browsing: self.browsing,
                list: self.game_list.clone(),
                filter: self.filter.clone(),
                filters: self.game_filters.clone(),
                last_played: self.last_played_open,
                layout: self.layout,
                position: self.position(),
            });
        }
        self.explore.active = true;
        self.explore.logos = self
            .all_systems
            .iter()
            .map(|system| {
                (
                    system.def.id.clone(),
                    self.load_explore_logo(&system.def.id),
                )
            })
            .collect();
        self.last_played_open = false;
        self.browsing = Browsing::Games;
        self.screen = Screen::Browse;
        self.explore.menu = ExploreMenu::Actions;
        if let Some(query) = query {
            self.explore.query = query;
            self.explore.selection = 0;
        }
        self.filter = self.explore.query.title.clone();
        self.game_filters.clear();
        self.message = None;
        self.resolve_view();
        self.filter_explore(true);
        self.start_explore();
    }

    fn remember_explore_pivot(&mut self) {
        if self.explore.active {
            self.explore
                .pivots
                .push((self.explore.query.clone(), self.game_list.selected()));
        }
    }

    fn open_explore_collection(&mut self, id: String) {
        let Some(collection) = self.settings.collections.get(&id) else {
            self.message = Some("Collection no longer exists.".into());
            self.dirty = true;
            return;
        };
        let query = collection.query.clone();
        self.remember_explore_pivot();
        self.open_explore(Some(query.clone()));
        self.explore
            .collection_edits
            .push(crate::explore::CollectionEdit {
                depth: self.explore.pivots.len(),
                id,
                original_query: query,
            });
    }

    fn explore_collection_edit(&self) -> Option<&crate::explore::CollectionEdit> {
        // A related-game pivot is an independent search, not an edit of
        // whichever collection was open before it.
        self.explore
            .collection_edits
            .last()
            .filter(|edit| edit.depth == self.explore.pivots.len())
    }

    fn indexed_library_request(&self, include_favorites: bool) -> crate::explore::Request {
        let sources = self
            .all_systems
            .iter()
            .filter(|system| {
                let category = display_category(
                    system,
                    self.settings.separate_handheld_category.unwrap_or(false),
                );
                (include_favorites || !is_favorites(system.category()))
                    && (self.show_hidden || !self.settings.hidden.contains(&system.def.id))
                    && self.categories.iter().any(|(name, _)| name == category)
            })
            .map(|system| crate::explore::Source {
                id: system.def.id.clone(),
                name: system.name().to_string(),
                category: display_category(
                    system,
                    self.settings.separate_handheld_category.unwrap_or(false),
                )
                .into(),
                config: system.to_config(),
                pack: crate::artwork_pack::selected_root(
                    &self.effective_artwork_pack_roots,
                    &system.def.id,
                )
                .map(PathBuf::from),
                error: self.source_problem(&system.def.id).map(str::to_string),
                revision: self.explore.source_revisions.get(&system.def.id).copied().unwrap_or(0),
            })
            .collect();
        crate::explore::Request {
            cache_dir: self.cache_dir.clone(),
            sources,
            hidden: if self.show_hidden {
                HashSet::new()
            } else {
                self.settings.hidden_paths.iter().cloned().collect()
            },
            language: crate::artwork_pack::normalized_language(
                self.scraper_settings.language.as_deref(),
            ),
            names: self.game_name_display,
            mra_filenames: self.settings.use_mra_filenames.unwrap_or(false),
            #[cfg(test)]
            previous: None,
        }
    }

    fn start_explore(&mut self) {
        if self.explore.job.is_some() || self.ai.previous_explore.is_some() {
            return;
        }
        let request = self.indexed_library_request(false);
        self.explore.restore_selection = Some((
            self.explore_selected().map(crate::explore::Entry::key),
            self.game_list.selected(),
        ));
        self.explore.catalogue = None;
        self.explore.favorite_rows.clear();
        self.explore.matches.clear();
        self.explore.up_level = None;
        self.game_list = ListState::new(0, self.geometry.visible);
        self.apply_geometry();
        match crate::explore::Job::start(request, self.explore.shared.clone()) {
            Ok(job) => {
                self.explore.job = Some(job);
                self.message = Some("Reading indexed library...".into());
            }
            Err(error) => {
                self.message = Some(error.to_string());
            }
        }
        self.dirty = true;
    }

    fn poll_explore(&mut self) {
        if self.explore.pending_resume.is_some()
            && self.source_resolution.is_none()
            && self.source_job.is_none()
            && self.provider_job.is_none()
            && self.build.is_none()
            && self.pending_restore.is_none()
        {
            let saved = self
                .explore
                .pending_resume
                .take()
                .expect("pending Explore return");
            if let Some(resume) = &saved.explore {
                self.open_explore(Some(resume.query.clone()));
                self.explore.pivots = resume.pivots.clone();
                self.explore.collection_edits = resume.collection_edits.clone();
                self.explore.restore_selection = Some((saved.selected_row.clone(), saved.selected));
                if self.explore.job.is_none() {
                    self.restore_explore_selection();
                    self.touch_selection();
                }
            }
        }
        loop {
            let Some(event) = self
                .explore
                .job
                .as_ref()
                .and_then(crate::explore::Job::try_recv)
            else {
                return;
            };
            match event {
                crate::explore::Event::Progress(name) => {
                    self.message = Some(format!("Reading indexed library\n{name}"))
                }
                crate::explore::Event::Ready(catalogue) => {
                    let summary = format!(
                        "{} games indexed for Explore; {} system/folder notices",
                        catalogue.entries.len(),
                        catalogue.omitted.len()
                    );
                    crate::note(&summary);
                    self.explore.catalogue = Some(catalogue);
                    self.refresh_explore_favourites();
                    self.explore.job = None;
                    self.message = None;
                    self.filter_explore(true);
                    self.restore_explore_selection();
                    self.touch_selection();
                    if let Some(catalogue) = &self.explore.catalogue {
                        if catalogue.rebuilt && !catalogue.omitted.is_empty() {
                            let coverage = format!("{} games available. {} notices about omitted indexed sources, folders or games.\n{}\nActions: Indexed Coverage for the complete report.", catalogue.entries.len(), catalogue.omitted.len(), catalogue.omitted[0]);
                            self.message = Some(match self.message.take() {
                                Some(reason) => format!("{reason}\n\n{coverage}"),
                                None => coverage,
                            });
                        }
                        if self.explore.shown_save_warning != catalogue.save_error {
                            self.explore.shown_save_warning.clone_from(&catalogue.save_error);
                            if let Some(warning) = &catalogue.save_error {
                                self.message = Some(match self.message.take() {
                                    Some(m) => format!("{m}\n\n{warning}"),
                                    None => warning.clone(),
                                });
                            }
                        }
                    }
                }
                crate::explore::Event::Cancelled => {
                    self.explore.job = None;
                    self.message = None;
                    self.explore.pivots.clear();
                    self.leave_explore();
                    self.message = Some("Explore Games: reading cancelled.".into());
                }
                crate::explore::Event::Failed(error) => {
                    self.explore.job = None;
                    self.message = None;
                    self.explore.pivots.clear();
                    self.leave_explore();
                    self.message = Some(error);
                }
            }
            if self.explore.job.is_none() {
                if let Some(warning) = self.explore.match_warning.take() {
                    self.message = Some(match self.message.take() {
                        Some(message) => format!("{message}\n\n{warning}"),
                        None => warning,
                    });
                }
            }
            self.dirty = true;
        }
    }

    fn filter_explore(&mut self, preserve: bool) {
        let selected = if preserve {
            self.explore.selection - usize::from(self.up_level_index().is_some_and(|up| up < self.explore.selection))
        } else {
            0
        };
        if !preserve {
            self.explore.selection = 0;
        }
        self.explore.up_level = None;
        if !self.explore.query.play_history.is_all() {
            if let Some(error) = self.explore.catalogue.as_ref().and_then(|c| c.played_error.clone()) {
                self.message = Some(error);
                self.explore.matches.clear();
                self.game_list = ListState::new(0, self.geometry.visible);
                self.touch_selection();
                return;
            }
        }
        self.explore.matches = self
            .explore
            .catalogue
            .as_ref()
            .map(|catalogue| self.explore.query.matching(catalogue))
            .unwrap_or_default();
        self.explore.revision = self.explore.revision.wrapping_add(1);
        self.game_list = ListState::new(self.explore.matches.len(), self.geometry.visible);
        self.game_list.select(selected);
        self.apply_geometry();
        self.touch_selection();
    }

    fn restore_explore_selection(&mut self) {
        if let Some((key, fallback)) = self.explore.restore_selection.take() {
            let selected = key
                .and_then(|key| {
                    self.explore.matches.iter().position(|at| {
                        self.explore
                            .catalogue
                            .as_ref()
                            .is_some_and(|catalogue| catalogue.entries[*at].key() == key)
                    }).map(|at| at + usize::from(self.up_level_index().is_some_and(|up| up <= at)))
                })
                .unwrap_or(fallback);
            self.game_list.select(selected);
            self.explore.selection = self.game_list.selected();
        }
    }

    fn leave_explore(&mut self) {
        if self.ai_leave_results() { return; }
        if self.explore_collection_edit().is_some() {
            self.explore.collection_edits.pop();
        }
        if let Some((query, selected)) = self.explore.pivots.pop() {
            self.explore.query = query;
            self.explore.selection = selected;
            self.filter = self.explore.query.title.clone();
            self.filter_explore(true);
            self.screen = Screen::Browse;
            self.resolve_view();
            self.apply_geometry();
            self.touch_selection();
            return;
        }
        self.explore.selection = self.game_list.selected();
        self.explore.active = false;
        self.explore.collection_edits.clear();
        if let Some(origin) = self.explore.origin.take() {
            self.browsing = origin.browsing;
            self.game_list = origin.list;
            self.filter = origin.filter;
            self.game_filters = origin.filters;
            self.last_played_open = origin.last_played;
            self.layout = origin.layout;
        }
        self.screen = Screen::Browse;
        self.message = None;
        self.resolve_view();
        self.apply_geometry();
        self.touch_selection();
    }

    fn explore_back(&mut self) -> bool {
        if self.screen == Screen::Browse {
            self.leave_explore();
            return true;
        }
        if self.screen != Screen::Context {
            return false;
        }
        if !self.save_context_view_if_changed() {
            return true;
        }
        match self.explore.menu.clone() {
            ExploreMenu::Values(_) | ExploreMenu::PlayHistory => self.explore_fields(),
            ExploreMenu::Collection(_) => self.explore_collections(),
            ExploreMenu::Fields | ExploreMenu::Collections => self.explore_actions(),
            ExploreMenu::Actions => {
                self.screen = Screen::Browse;
                self.resolve_view();
                self.apply_geometry();
                self.touch_selection();
            }
        }
        true
    }

    fn explore_menu(&mut self, mode: ExploreMenu, rows: Vec<String>) {
        self.explore.menu = mode;
        self.context_page = None;
        self.menu = rows;
        if matches!(
            self.explore.menu,
            ExploreMenu::Actions | ExploreMenu::Collection(_)
        ) && self.home_pin_target().is_some()
        {
            self.menu.push(ADD_HOME.into());
        }
        self.menu_list = ListState::new(self.menu.len(), self.geometry.visible);
        self.screen = Screen::Context;
        self.apply_geometry();
        self.dirty = true;
    }

    fn explore_actions(&mut self) {
        let mut actions = vec![FILTER_GAMES.into(), SEARCH.into(), CLEAR_FILTERS.into()];
        let guide = self.ai.previous_explore.is_some();
        if guide && self.ai.guide.as_ref().is_some_and(|g|!g.unmatched.is_empty()) {actions.insert(0,AI_UNMATCHED.into());}
        if guide && self.ai.guide.as_ref().is_some_and(|g|g.asked.is_some()) {actions.insert(0,AI_ASK_AGAIN.into());}
        if guide && self.ai_selected_pick().is_some() {actions.insert(0,AI_PICK_INFO.into());}
        if self
            .explore_collection_edit()
            .is_some_and(|edit| edit.original_query != self.explore.query)
        {
            actions.push(UPDATE_COLLECTION.into());
        }
        if !guide {actions.extend([
            SAVE_COLLECTION.into(),
            OPEN_COLLECTION.into(),
            EXPLORE_COVERAGE.into(),
        ]);}
        if !self.filter.is_empty() {
            actions.push(CLEAR_SEARCH.into());
        }
        if self.explore_selected().is_some() {
            actions.push(GAME_INFORMATION.into());
        }
        actions.push(CHANGE_VIEW.into());
        if guide && self.has_custom_view() {actions.push(USE_GLOBAL_VIEW.into());}
        actions.extend(self.custom_view_actions());
        if let Some(game) = self.selected_core_game() {
            if self.game_family_action(&game) {
                actions.push(GAME_LAUNCH_CORE.into());
            }
            actions.push(GAME_CORE_VERSION.into());
        }
        if self.selected_pack_match_target().is_some() {
            actions.push(ARTWORK_PACK_MATCH.into());
        }
        if self.selected_game().is_some() {
            actions.push(
                if self
                    .selected_game()
                    .is_some_and(|target| self.favorites.holds(&target))
                {
                    REMOVE_FAVORITE.into()
                } else {
                    ADD_FAVORITE.into()
                },
            );
        }
        if !guide {actions.extend(self.explore_pivots());}
        self.context_actions = actions.clone();
        self.explore_menu(ExploreMenu::Actions, actions);
    }

    fn explore_menu_heading(&self) -> String {
        match &self.explore.menu {
            ExploreMenu::Actions => "Actions".into(),
            ExploreMenu::Fields => "Explore / Filters".into(),
            ExploreMenu::PlayHistory => "Explore / Play history".into(),
            ExploreMenu::Values(facet) => format!("Explore / {}", facet.label()),
            ExploreMenu::Collections => "Saved Collections".into(),
            ExploreMenu::Collection(_) => "Collection Actions".into(),
        }
    }

    fn explore_fields(&mut self) {
        self.explore_menu(
            ExploreMenu::Fields,
            crate::explore::Facet::ALL
                .into_iter()
                .map(|facet| facet.label().into())
                .chain(std::iter::once("Play history".into()))
                .collect(),
        );
    }

    fn explore_collections(&mut self) {
        let mut collections: Vec<_> = self.settings.collections.iter().collect();
        collections.sort_by_cached_key(|(_, collection)| collection.name.to_lowercase());
        let rows = collections
            .iter()
            .map(|(_, collection)| collection.name.clone())
            .collect();
        self.explore.collection_ids = collections.iter().map(|(id, _)| (*id).clone()).collect();
        self.explore_menu(ExploreMenu::Collections, rows);
    }

    fn explore_menu_value(&self, at: usize) -> String {
        match &self.explore.menu {
            ExploreMenu::Fields if at == crate::explore::Facet::ALL.len() => {
                self.explore.query.play_history.label().into()
            },
            ExploreMenu::Fields => crate::explore::Facet::ALL
                .get(at)
                .map(|facet| self.explore.query.label(*facet))
                .unwrap_or_default(),
            ExploreMenu::Values(_) => self
                .explore
                .choices
                .get(at)
                .map(|choice| choice.count.to_string())
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn accept_explore_menu(&mut self) -> bool {
        let at = self.menu_list.selected();
        let choice = self.menu.get(at).cloned().unwrap_or_default();
        match self.explore.menu.clone() {
            ExploreMenu::Fields => {
                if at == crate::explore::Facet::ALL.len() {
                    let choices = crate::explore::PlayHistory::VALUES;
                    self.explore_menu(ExploreMenu::PlayHistory, choices.iter().map(|v| v.label().into()).collect());
                    if let Some(i) = choices.iter().position(|v| *v == self.explore.query.play_history) {
                        self.menu_list.select(i);
                    }
                    return true;
                }
                let Some(facet) = crate::explore::Facet::ALL.get(at).copied() else {
                    return true;
                };
                self.explore.choices = self
                    .explore
                    .catalogue
                    .as_ref()
                    .map(|catalogue| self.explore.query.choices(catalogue, facet))
                    .unwrap_or_default();
                let rows = self
                    .explore
                    .choices
                    .iter()
                    .map(|choice| {
                        if facet == crate::explore::Facet::System {
                            choice
                                .criterion
                                .as_ref()
                                .and_then(|criterion| {
                                    self.all_systems
                                        .iter()
                                        .find(|system| system.def.id == criterion.label())
                                })
                                .map(|system| system.name().to_string())
                                .unwrap_or_else(|| choice.label().into())
                        } else {
                            choice.label().into()
                        }
                    })
                    .collect();
                self.explore_menu(ExploreMenu::Values(facet), rows);
            }
            ExploreMenu::PlayHistory => {
                if let Some(value) = crate::explore::PlayHistory::VALUES.get(at) {
                    self.explore.query.play_history = *value;
                    self.filter_explore(false);
                }
                self.explore_fields();
                self.menu_list.select(crate::explore::Facet::ALL.len());
            }
            ExploreMenu::Values(facet) => {
                if let Some(choice) = self.explore.choices.get(at) {
                    self.explore.query.choose(facet, choice.criterion.clone());
                    self.filter_explore(false);
                }
                self.explore_fields();
            }
            ExploreMenu::Collections => {
                if let Some(id) = self.explore.collection_ids.get(at).cloned() {
                    self.explore_menu(
                        ExploreMenu::Collection(id),
                        vec!["Open".into(), "Rename".into(), "Delete".into()],
                    );
                }
            }
            ExploreMenu::Collection(id) => match choice.as_str() {
                "Open" => self.open_explore_collection(id),
                "Rename" => {
                    if let Some(collection) = self.settings.collections.get(&id) {
                        self.open_name_keyboard(
                            NamePurpose::RenameCollection(id),
                            collection.name.clone(),
                        );
                    }
                }
                "Delete" => {
                    let mut settings = self.settings.clone();
                    settings.collections.remove(&id);
                    match settings.save(&self.settings_path) {
                        Ok(outcome) => {
                            self.settings = settings;
                            self.explore_collections();
                            self.explore_save_warning(outcome);
                        }
                        Err(error) => self.message = Some(error.to_string()),
                    }
                }
                _ => {}
            },
            ExploreMenu::Actions => match choice.as_str() {
                AI_UNMATCHED => {
                    self.screen = Screen::Browse;
                    self.apply_geometry();
                    self.message = self.ai.guide.as_ref().map(ai_unmatched_text);
                }
                AI_PICK_INFO => { if let Some(index)=self.ai_selected_pick(){self.ai_story(index);} },
                AI_ASK_AGAIN => {
                    self.ai.selected=self.ai_selected_pick().unwrap_or(0);
                    if let Err(error)=self.ai_ask_again(None,false){self.ai_fail(error);}
                }
                FILTER_GAMES => self.explore_fields(),
                SAVE_COLLECTION => {
                    self.open_name_keyboard(NamePurpose::SaveCollection, String::new())
                }
                UPDATE_COLLECTION => self.update_explore_collection(),
                OPEN_COLLECTION => self.explore_collections(),
                EXPLORE_COVERAGE => {
                    self.screen = Screen::Browse;
                    self.message = self.explore.catalogue.as_ref().map(|catalogue| {
                        let mut text = format!(
                            "{} indexed games\nOnly indexed, visible systems are included.\n",
                            catalogue.entries.len()
                        );
                        if catalogue.omitted.is_empty() {
                            text.push_str("No omitted indexed sources.");
                        } else {
                            text.push_str(&catalogue.omitted.join("\n"));
                        }
                        if let Some(warning) = &catalogue.save_error {
                            text.push_str("\n\n");
                            text.push_str(warning);
                        }
                        text
                    });
                    self.apply_geometry();
                    self.touch_selection();
                }
                MORE_DEVELOPER | MORE_PUBLISHER | SAME_GENRE => self.explore_pivot(&choice),
                _ => return false,
            },
        }
        self.dirty = true;
        true
    }

    fn explore_save_warning(&mut self, outcome: SaveOutcome) {
        if let SaveOutcome::InstalledWithWarning(warning) = outcome {
            self.message = Some(warning.to_string());
        }
    }

    fn update_explore_collection(&mut self) {
        let Some(edit) = self.explore_collection_edit() else {
            return;
        };
        let mut settings = self.settings.clone();
        let Some(collection) = settings.collections.get_mut(&edit.id) else {
            self.message = Some("Collection no longer exists.".into());
            return;
        };
        if collection.query != edit.original_query {
            self.message = Some("This collection changed since it was opened. Reopen it before updating its filters.".into());
            return;
        }
        collection.query.clone_from(&self.explore.query);
        match settings.save(&self.settings_path) {
            Ok(outcome) => {
                self.settings = settings;
                self.explore
                    .collection_edits
                    .last_mut()
                    .expect("open collection")
                    .original_query
                    .clone_from(&self.explore.query);
                self.context_view_changed = false;
                self.explore_back();
                self.message = Some("Collection updated.".into());
                self.explore_save_warning(outcome);
            }
            Err(error) => self.message = Some(error.to_string()),
        }
    }

    fn save_explore_collection(&mut self, id: Option<&str>, draft: &str) {
        let name = match crate::explore::collection_name(draft, &self.settings.collections, id) {
            Ok(name) => name,
            Err(error) => {
                self.message = Some(error.to_string());
                self.dirty = true;
                return;
            }
        };
        let mut settings = self.settings.clone();
        if let Some(id) = id {
            let Some(collection) = settings.collections.get_mut(id) else {
                self.message = Some("Collection no longer exists.".into());
                return;
            };
            collection.name = name;
        } else {
            let (id, next) =
                crate::explore::next_collection_id(&settings.collections, settings.next_collection);
            settings.next_collection = next;
            settings.collections.insert(
                id,
                crate::explore::Collection {
                    name,
                    query: self.explore.query.clone(),
                },
            );
        }
        match settings.save(&self.settings_path) {
            Ok(outcome) => {
                self.settings = settings;
                self.explore_collections();
                self.explore_save_warning(outcome);
            }
            Err(error) => self.message = Some(error.to_string()),
        }
        self.dirty = true;
    }

    fn explore_pivots(&self) -> Vec<String> {
        let Some(row) = self.browse_row(self.game_list.selected()).filter(|row| {
            self.browsing == Browsing::Games && matches!(row.kind, browse::Kind::Play(_))
        }) else {
            return Vec::new();
        };
        [
            (GameFilterField::Developer, MORE_DEVELOPER),
            (GameFilterField::Publisher, MORE_PUBLISHER),
            (GameFilterField::Genre, SAME_GENRE),
        ]
        .into_iter()
        .filter(|(field, _)| field.value(row).is_some())
        .map(|(_, label)| label.to_string())
        .collect()
    }

    fn refresh_explore_favourites(&mut self) {
        self.explore.favorite_rows.clear();
        if let Some(catalogue) = &self.explore.catalogue {
            for (index,entry) in catalogue.entries.iter().enumerate() {
                let favorite = row_target(&entry.row).is_some_and(|target| self.favorites.holds(&target));
                if favorite != entry.row.favorite {
                    let mut item = entry.clone();
                    item.row.favorite = favorite;
                    self.explore.favorite_rows.insert(index,item);
                }
            }
        }
    }

    fn explore_pivot(&mut self, action: &str) {
        let field = match action {
            MORE_DEVELOPER => GameFilterField::Developer,
            MORE_PUBLISHER => GameFilterField::Publisher,
            _ => GameFilterField::Genre,
        };
        let Some(value) = self
            .browse_row(self.game_list.selected())
            .and_then(|row| field.value(row))
            .map(str::to_string)
        else {
            return;
        };
        let mut query = crate::explore::Query::default();
        query.fields[field.index()] = Some(crate::game_filter::Criterion::Known {
            key: value.to_lowercase(),
            label: value,
        });
        self.remember_explore_pivot();
        self.open_explore(Some(query));
    }

    fn handle_explore_input(&mut self, action: Action) -> bool {
        if self.home.menu.is_some() {
            return false;
        }
        if self.explore.job.is_some() {
            if matches!(action, Action::Quit) {
                if let Some(job) = &self.explore.job {
                    job.cancel();
                }
                self.explore.job = None;
                self.explore.pivots.clear();
                self.leave_explore();
                self.message = Some(match self.explore.match_warning.take() {
                    Some(warning) => format!("Explore Games: reading cancelled.\n\n{warning}"),
                    None => "Explore Games: reading cancelled.".into(),
                });
            }
            self.last_input = Instant::now();
            return true;
        }
        if self.explore.active
            && self.screen == Screen::NameKeyboard
            && self.message.is_none()
            && matches!(
                self.name_keyboard_purpose,
                NamePurpose::SaveCollection | NamePurpose::RenameCollection(_)
            )
        {
            if action == Action::Quit {
                self.explore_actions();
                return true;
            }
            if action != Action::Accept {
                return false;
            }
            match name_keyboard::keys(self.name_keyboard_page, true)
                .get(self.name_keyboard_list.selected())
            {
                Some(NameKey::Save) => {
                    self.finish_name_keyboard();
                    return true;
                }
                Some(NameKey::Cancel) => {
                    self.explore_actions();
                    return true;
                }
                _ => {}
            }
        }
        false
    }
}

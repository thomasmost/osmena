# Diagnostics: test plan and results

Written on 2026-12-03 against osmena `a98be7b` and nautilus `e10c884` (pushed as build 109). Since then osmena `edf283b` made a release that a native menu or a dialog took a line of the run log and no incident (and `15ed64a` reworded the report that remains); Nautilus pins them from build 111.
Design: `docs/design-plans/2026-12-02-diagnostics.md`. The implementation plan is not in the repository; the hand checklist it held is reproduced in "The hand checklist" below.

Coverage: 49 criteria. 44 held by an automated test (10 of them also by a scripted launch); 4 by the scripted run only (AC7.1 to AC7.4); 0 seen by hand; 1 not checked at all (AC6.7). Nineteen criteria also name a hand step that is not yet performed, and their hand part is not checked. Five criteria have a part that no test holds (AC3.10's event-to-report wiring for its three kinds, AC4.4's copy to the clipboard and opening of the folder in the shell, AC5.1's one-second figure, AC5.2's reconciliation after a menu, AC6.2's exit code); see "Not checked, and why".

## How it was run

- **Automated:** osmena `cargo test --workspace --features osmena-engine/glutin`: osmena-core 383 passed; osmena-chrome 345 passed, 7 ignored; osmena-shell 327 passed, 3 ignored (332 with `osmena-shell/test-hooks`); osmena-engine 7; osmena-xtask 6. Clippy with `-D warnings` and `cargo fmt --all --check` clean. osmena's CI green on macOS and Windows at `a98be7b` (run 47146449406). Nautilus at `e10c884`: `cargo test --workspace` 463 passed (nautilus-engine) and 3 (xtask); `cargo test --workspace --all-features` 477 passed (nautilus-engine) and 3 (xtask); clippy clean with and without `--all-features`. Nautilus's CI green on macos-15, macos-15-intel and windows-2025, with its packaging and release (run 47155479140).
- **Scripted run:** `nautilus/ci/diagnostics/run.sh` on the `test-hooks` bundle built at Nautilus `f970354` against osmena `a98be7b` (`e10c884`, the released revision, fixed the Windows test that failed in the run of `f970354`), Apple silicon, macOS 15.5, CEF 156, five launches on scratch `--data-dir`s: `wedge` (fault `wedge@4,show@8,save@10`), `panic`, `block` (a 20 s block), `kill` (`kill -9`) and `stall` (a 5 s block that ends). Result: exit 0, `RESULT PASS`, 91 PASS lines and no FAIL.
- **By hand:** not yet performed. The hand checklist below was given to the owner on 2026-12-03; the release was pushed before it. No step has been performed, so no hand check passes.
- **Not run anywhere:** Windows beyond CI's build, tests and packaging (no browser was run there); Linux; Paladin (not built against this osmena).

## Prerequisites to repeat it

- `export CEF_PATH=~/.local/share/cef-156`; CMake and Ninja on `PATH`.
- `cargo xtask bundle-mac --features test-hooks` for the scripted run and the induced panic; `cargo xtask bundle-mac` for everything else.
- Every launch with `--data-dir <scratch>`; `git checkout -- Cargo.lock` in Nautilus afterwards.

## The criteria

"Test" is a unit test or a test in the chrome's rig. "Scripted" is a launch of `ci/diagnostics/run.sh`. "Hand" is a step of the hand checklist below. Test names are the paths cargo prints, prefixed with their crate (`osmena_shell`, `osmena_chrome`, `osmena_core`, `nautilus_engine`).

### diagnostics.AC1: The recording

| Criterion | What it says | Expected check | Checked by | Result |
|---|---|---|---|---|
| AC1.1 | A run log with its header and a line per command, engine event, press and release, menu and dialog | Test (Phase 2: the run log, the journal lines); Hand steps 1, 8, 11 | `osmena_shell::diagnostics::run_log::tests::the_header_names_the_run_and_what_ran_it`; `osmena_shell::diagnostics::tests::a_journal_line_is_in_the_run_log_when_the_call_returns`; hand: not yet performed (steps 1, 8, 11) | pass (test); by hand: not checked |
| AC1.2 | The shell's and engine's debug lines are in the run log whatever `RUST_LOG` shows; stderr unchanged | Test (Phase 2: the tee); Scripted (any launch: a `log DEBUG nautilus_engine` line with `RUST_LOG=info`) | `osmena_shell::diagnostics::logger::tests::every_record_the_browsers_logger_wanted_reaches_it_unchanged`; `osmena_shell::diagnostics::logger::tests::debug_lines_of_the_shell_are_recorded_whatever_is_shown`; `osmena_shell::diagnostics::logger::tests::the_engines_and_the_binarys_crates_are_recorded_by_prefix` | pass (test); the scripted output has no PASS line for it; the size run (default `RUST_LOG`) has 59 engine DEBUG lines in its run log |
| AC1.3 | A line is on disk before the recording call returns | Test (Phase 2: a line is in the file when the recording call returns) | `osmena_shell::diagnostics::run_log::tests::a_line_is_on_disk_when_the_call_returns` | pass (test) |
| AC1.4 | No typed text, no unmodified key name, no query or fragment | Test (Phase 1: `page_address`; Phase 2: the journal never holds a key name); Hand step 1 | `osmena_core::diagnostics::tests::a_page_address_loses_its_query_its_fragment_and_its_credentials`; `osmena_core::diagnostics::tests::a_rendered_report_carries_no_query_and_no_fragment`; `osmena_shell::diagnostics::lines::tests::a_plain_key_is_never_named`; `osmena_shell::diagnostics::logger::tests::page_text_is_never_recorded_at_info_or_debug_whatever_the_prefixes`; hand: not yet performed (step 1) | pass (test); by hand: not checked |
| AC1.5 | Five run logs, fifty reports, two parts at the cap | Test (Phase 2: retention, the cap) | `osmena_shell::diagnostics::run_log::tests::past_the_cap_the_log_goes_on_in_a_second_part`; `osmena_shell::diagnostics::retention::tests::the_logs_of_the_newest_five_runs_are_kept`; `osmena_shell::diagnostics::retention::tests::the_newest_fifty_reports_are_kept_with_their_samples` | pass (test) |
| AC1.6 | An unwritable directory: one warning, the browser runs, the panel says so | Test (Phase 2: the warning; Phase 4: the panel's notice) | `osmena_shell::diagnostics::tests::a_directory_that_cannot_be_made_costs_a_reason_and_nothing_else`; `osmena_chrome::diagnostics::tests::the_panel_says_when_reports_cannot_be_saved` | pass (test) |
| AC1.7 | No logger handed over: the journal without the log | Test (Phase 2) | `osmena_shell::diagnostics::tests::the_log_and_the_journal_keep_apart`; `osmena_shell::diagnostics::tests::a_recorder_that_can_save_nothing_still_composes`; `osmena_shell::diagnostics::tests::a_journal_line_is_in_the_run_log_when_the_call_returns` | pass (test, indirect: the recorder's tests run with no logger installed, e.g. `osmena_shell::diagnostics::tests::a_journal_line_is_in_the_run_log_when_the_call_returns`); no test starts a browser without `install_logger` |

### diagnostics.AC2: The report

| Criterion | What it says | Expected check | Checked by | Result |
|---|---|---|---|---|
| AC2.1 | One Markdown file, sections in order | Test (Phase 1: `render`); Hand step 4 | `osmena_core::diagnostics::tests::a_report_has_its_sections_in_order`; hand: not yet performed (step 4) | pass (test); by hand: not checked |
| AC2.2 | Findings name the state, its age and the owning file, worst first | Test (Phase 1: each rule) | `osmena_core::diagnostics::tests::findings_are_ordered_worst_first_and_keep_their_order_within_a_severity`; `osmena_core::diagnostics::tests::every_owner_names_a_file` | pass (test) |
| AC2.3 | The snapshot per window: where a press would go and why, counts, tabs, the engine's facts | Test (Phase 1: the renderer; Phase 2: `input_facts`); Scripted `wedge` (the saved report) | `osmena_core::diagnostics::tests::a_snapshot_prints_where_a_press_would_go_and_why`; `nautilus_engine::facts::tests::a_healthy_view_has_its_facts_and_no_concern`; scripted `wedge`: "the saved report records the data: tab with a placeholder title and address data:" | pass (test, scripted) |
| AC2.4 | A report before any snapshot says so | Test (Phase 1) | `osmena_core::diagnostics::tests::a_report_written_before_any_snapshot_says_so_and_keeps_the_journal_and_the_log` | pass (test) |
| AC2.5 | `README.md` in the directory | Test (Phase 1: the text; Phase 2: written when missing); Task 2's smoke run | `osmena_core::diagnostics::tests::the_readme_says_what_the_files_are_and_where_to_start`; `osmena_shell::diagnostics::retention::tests::preparing_a_directory_writes_the_readme_once_and_removes_nothing`; smoke run (plain bundle, `--exit-after 8`): the directory held `README.md` | pass (test; smoke run) |

### diagnostics.AC3: Detection

| Criterion | What it says | Expected check | Checked by | Result |
|---|---|---|---|---|
| AC3.1 | A panic on any thread writes a report before unwinding | Test (Phase 2: the hook on a spawned thread); Scripted `panic` | `osmena_shell::diagnostics::panic::tests::a_panic_on_a_spawned_thread_is_reported_once_however_many_hooks_are_stacked`; scripted `panic`: "panic: a panic report was written" | pass (test, scripted) |
| AC3.2 | The same site again: a counted line, no second report | Test (Phase 2) | `osmena_shell::diagnostics::tests::the_same_site_again_is_a_counted_line_and_no_report` | pass (test) |
| AC3.3 | A 2 s stall that ends is an incident with length, phase and a sample | Test (Phase 3: the judge); Scripted `stall` (the `incident  stall` line with its length and phase, and `stall-*-sample.txt`) | `osmena_shell::diagnostics::watchdog::tests::two_seconds_unanswered_begin_a_stall_and_the_answer_ends_it`; `osmena_shell::diagnostics::watchdog::tests::a_stall_reads_with_its_length_its_phase_and_its_sample`; scripted `stall`: "the run log has a stall incident after the fault was due", "the incident gives its length and its phase", "the length is the block's, to within two ticks", "a sample of the threads was written after the fault was due" | pass (test, scripted) |
| AC3.4 | 15 s unanswered: a hang report on disk then, two samples by the end | Test (Phase 3: the judge); Scripted `block` | `osmena_shell::diagnostics::watchdog::tests::fifteen_seconds_unanswered_are_a_hang_reported_once`; `osmena_shell::diagnostics::watchdog::tests::the_second_sample_is_added_only_if_it_gives_a_stack`; scripted `block`: "the hang report is written before the block can end", "both samples are on disk by the exit" | pass (test, scripted) |
| AC3.5 | A menu, dialog or window drag open for a minute is neither | Test (Phase 3: the judge's modal phase) | `osmena_shell::diagnostics::watchdog::tests::a_modal_phase_of_a_minute_is_neither_a_stall_nor_a_hang` | pass (test) |
| AC3.6 | A process suspended for a minute is neither | Test (Phase 3: a late tick) | `osmena_shell::diagnostics::watchdog::tests::a_gap_of_a_minute_after_the_work_is_still_a_suspension`; `osmena_shell::diagnostics::watchdog::tests::a_tick_that_comes_late_starts_the_count_again`; `osmena_shell::diagnostics::starvation::tests::a_process_suspended_for_a_minute_is_not_starved_on_resuming` | pass (test) |
| AC3.7 | A death leaves `<run>-post-mortem.md` from the watcher, with the `.ips` crashed thread when there is one | Test (Phase 3: the watcher as a child, the `.ips` reader); Scripted `kill` | `osmena_shell::diagnostics::post_mortem::tests::a_dead_run_is_not_settled_by_its_tail_and_gets_its_post_mortem`; `osmena_shell::diagnostics::post_mortem::tests::a_crash_file_gives_the_exception_and_the_crashed_threads_frames`; scripted `kill`: "kill: a post-mortem was written within 30 s", "kill: the post-mortem names the run that died and carries its tail"; the post-mortem appeared 10.2 s after the kill | pass (test, scripted) |
| AC3.8 | The next start writes it when the watcher did not, and never twice | Test (Phase 3) | `osmena_shell::diagnostics::post_mortem::tests::the_next_start_writes_up_a_dead_run_once_and_leaves_live_and_clean_ones`; `osmena_shell::diagnostics::post_mortem::tests::a_post_mortem_is_written_once_by_whoever_comes_first` | pass (test) |
| AC3.9 | A clean exit: no post-mortem, the watcher gone | Test (Phase 3: the pipe's `clean`); Hand step 11; every scripted launch that exits at `--exit-after` | `osmena_shell::diagnostics::post_mortem::tests::a_clean_run_gets_no_post_mortem`; `osmena_shell::diagnostics::post_mortem::tests::a_pipe_that_closes_after_the_word_is_a_clean_exit_and_leaves_nothing`; scripted: "no post-mortem for a clean exit" and "no process of the launch is left running" in `wedge`, `panic`, `block` and `stall`; hand: not yet performed (step 11) | pass (test, scripted); by hand: not checked |
| AC3.10 | A crashed tab, an engine error, an unresponsive page: an incident with a report, one per kind per minute | Test (Phase 2: crashed tab, engine error, the limit; Phase 6: unresponsive); Hand steps 9, 10 | `osmena_shell::diagnostics::lines::tests::a_crashed_tab_says_so_with_a_concern_and_no_query`; `osmena_shell::diagnostics::tests::a_second_report_of_a_kind_within_the_minute_is_an_incident_only`; `osmena_shell::diagnostics::tests::a_report_is_a_file_named_for_its_kind_and_listed_with_the_incident`; `osmena_shell::app::tests::the_unresponsive_line_names_the_tab_and_its_page`; `osmena_core::event::tests::the_engines_word_sets_and_clears_an_unresponsive_tab`; `osmena_chrome::chrome::diagnostics_tests::an_unresponsive_active_tab_shows_the_bar_and_another_tabs_does_not`; the shell's wiring in `app.rs`: no test; hand: not yet performed (steps 9, 10) | the recorder writes a report for the tab-crashed and engine-error kinds and limits a kind to one a minute: pass (test: `osmena_shell::diagnostics::tests::a_second_report_of_a_kind_within_the_minute_is_an_incident_only`, which writes `tab-crashed` and `engine-error` reports, and `osmena_shell::diagnostics::tests::a_report_is_a_file_named_for_its_kind_and_listed_with_the_incident`); the unresponsive incident's line: pass (`osmena_shell::app::tests::the_unresponsive_line_names_the_tab_and_its_page`); the shell's turning of a crashed tab, an engine error or an unresponsive page into a report (`app.rs`, `trouble` and the `TabUnresponsive` arm): no test, not checked; by hand: not checked |

### diagnostics.AC4: The panel

| Criterion | What it says | Expected check | Checked by | Result |
|---|---|---|---|---|
| AC4.1 | The chord opens and closes the panel; it is in the keymap editor | Test (Phase 4: the keymap, the rig); Hand steps 1, 2 | `osmena_core::keymap::tests::diagnostics_has_its_chord_on_each_platform`; `osmena_chrome::input::tests::the_default_diagnostics_chord_is_a_command_with_the_panel_open_or_shut`; `osmena_core::keymap::tests::the_diagnostics_chord_can_be_changed`; hand: not yet performed (steps 1, 2) | pass (test); by hand: not checked |
| AC4.2 | It runs at once with a page holding the keyboard; the page is not sent the key | Test (Phase 4: `page_first`, the reserved list); Hand step 1 | `osmena_chrome::routing::tests::a_commands_key_goes_to_the_page_first_only_where_the_page_can_answer`; `osmena_core::keymap::tests::only_the_tab_window_quit_and_diagnostics_commands_are_kept_from_the_page`; hand: not yet performed (step 1) | pass (test); by hand: not checked |
| AC4.3 | Every row and action by keys alone | Test (Phase 4: the rig, no pointer event sent); Hand step 3 | `osmena_chrome::chrome::diagnostics_tests::every_row_is_reached_with_the_arrow_keys`; `osmena_chrome::chrome::diagnostics_tests::the_keys_keep_the_focused_row_in_the_list`; `osmena_chrome::chrome::diagnostics_tests::escape_closes_the_panel_and_runs_nothing`; hand: not yet performed (step 3) | pass (test); by hand: not checked |
| AC4.4 | Save, Copy, Show folder | Test (Phase 4: the commands and actions); Scripted `wedge` (`save`); Hand step 4 | `osmena_chrome::chrome::diagnostics_tests::the_letters_run_the_actions`; `osmena_chrome::chrome::diagnostics_tests::enter_runs_each_action_in_turn`; scripted `wedge`: "wedge: 'Save report' wrote a requested report"; hand: not yet performed (step 4) | pass (test, scripted) for the actions and Save's report; the clipboard's contents and the folder's opening: not checked; by hand: not checked |
| AC4.5 | The pointer test's counts and the system's word, in the saved report | Test (Phase 4); Hand step 4 | `osmena_core::diagnostics::tests::the_pointer_test_stands_at_the_head_of_the_snapshot`; `osmena_shell::diagnostics::panel::tests::a_bare_report_is_a_requested_report_with_the_pointer_test`; hand: not yet performed (step 4) | pass (test); by hand: not checked |
| AC4.6 | The panel in full screen | Test (Phase 4: the rig in full screen); Hand step 6 | `osmena_chrome::chrome::diagnostics_tests::in_full_screen_the_panel_is_drawn_and_answers_its_keys`; hand: not yet performed (step 6) | pass (test); by hand: not checked |
| AC4.7 | In the View menu and the window menu, with its chord | Test (Phase 4: `menus.rs`); Hand step 7 | `osmena_chrome::menus::tests::window_menu_carries_the_keymap_chords_and_commands` (window menu); `osmena_chrome::menus::page_menu_tests::the_menu_bar_is_the_application_menu_then_the_eight_menus` (View menu: the Diagnostics entry's command and chord); `osmena_chrome::menus::page_menu_tests::without_a_window_the_menu_bar_keeps_only_what_needs_none` (View menu: Diagnostics disabled with no window); hand: not yet performed (step 7) | pass (test); by hand: not checked |
| AC4.8 | No key reaches the page while it is open | Test (Phase 4: `takes_every_key`); Hand step 3 | `osmena_chrome::chrome::diagnostics_tests::the_open_panel_takes_every_key_and_the_pointer_from_the_page`; `osmena_chrome::chrome::diagnostics_tests::a_field_under_the_panel_gets_none_of_its_keys`; hand: not yet performed (step 3) | pass (test); by hand: not checked |

### diagnostics.AC5: Input that is stuck

| Criterion | What it says | Expected check | Checked by | Result |
|---|---|---|---|---|
| AC5.1 | A capture holding a button the system reports up is ended within a second, with an incident | Test (Phase 5: the reconciliation); Scripted `wedge`; Hand step 8 | `osmena_chrome::routing::tests::a_capture_ended_by_reconciling_has_no_age_left`; `osmena_core::diagnostics::tests::a_capture_holding_a_button_the_system_reports_up_is_an_error`; scripted `wedge`: "the run log has an input-wedge incident", "healed within 6000 ms of the run", "the incident is marked healed", "the incident names the button, the side and the view"; hand: not yet performed (step 8) | pass (test, scripted) for the heal and its incident; the one-second figure: the scripted check's bound is 6000 ms, and no test by name fixes one second: not checked; by hand: not checked |
| AC5.2 | The same as soon as a native menu or dialog returns | Hand step 8 (the journal after the menu); Test (Phase 5, the pure part) | `osmena_chrome::routing::tests::nothing_is_reconciled_without_the_systems_answer` and `osmena_chrome::routing::tests::a_capture_ended_by_reconciling_has_no_age_left` (the pure part); the after-menu journal: hand: not yet performed (step 8) | pure part: pass (test); after a menu: not checked; by hand: not checked |
| AC5.3 | A folder list whose folder left is closed in the next frame and recorded | Test (Phase 5: the rig) | `osmena_core::diagnostics::tests::a_folder_list_whose_folder_left_the_window_is_an_error`; `osmena_chrome::chrome::diagnostics_tests::a_folder_list_closes_when_its_folder_leaves_the_window` | pass (test) |
| AC5.4 | A prompt and the Launch Panel drawn in full screen; the folder list and suggestions close on entering it | Test (Phase 4 and Phase 5: the rig); Hand step 6 | `osmena_chrome::chrome::diagnostics_tests::in_full_screen_the_launch_panel_is_drawn_and_answers_escape`; `osmena_chrome::chrome::diagnostics_tests::the_suggestions_close_when_the_window_enters_full_screen`; `osmena_chrome::chrome::diagnostics_tests::a_folder_list_closes_when_the_window_enters_full_screen`; hand: not yet performed (step 6) | pass (test); by hand: not checked |
| AC5.5 | `pointer-starved` once, with the process's windows; the first event afterwards journaled | Test (Phase 5: the check, fed the system's answers) | `osmena_shell::diagnostics::starvation::tests::a_moving_pointer_with_no_events_for_three_seconds_is_starved_once`; `osmena_shell::diagnostics::starvation::tests::the_first_event_afterwards_says_how_long_none_had_come` | pass (test) |
| AC5.6 | No `pointer-starved` during a file drag, a held button, an open menu, a covering window | Test (Phase 5: each exclusion) | `osmena_shell::diagnostics::starvation::tests::nothing_is_starved_while_files_are_dragged_in`; `osmena_shell::diagnostics::starvation::tests::nothing_is_starved_while_a_button_is_down`; `osmena_shell::diagnostics::starvation::tests::nothing_is_starved_while_a_native_menu_is_open`; `osmena_shell::diagnostics::starvation::tests::nothing_is_starved_under_another_window` | pass (test) |
| AC5.7 | "Reset input" lets go of everything, after an `input-wedge` report | Test (Phase 5: the rig); Hand step 5 | `osmena_chrome::chrome::diagnostics_tests::reset_input_lets_go_of_every_hold_but_a_question`; `osmena_chrome::chrome::diagnostics_tests::reset_input_closes_the_launch_panel_and_the_suggestions`; hand: not yet performed (step 5) | pass (test); by hand: not checked |
| AC5.8 | Nautilus: a view whose renderer ended keeps no drag, files, menu point or pause | Test (Phase 7: the state dropped at a renderer's end) | `nautilus_engine::delegate::tests::a_renderers_end_leaves_the_view_holding_nothing` | pass (test) |

### diagnostics.AC6: Containment

| Criterion | What it says | Expected check | Checked by | Result |
|---|---|---|---|---|
| AC6.1 | A panic in one profile's turn: that profile reopens from its session, the others untouched | Test (Phase 6: the boundary with a stand-in profile); Scripted `panic`; Hand step 12 | `osmena_shell::boundary::tests::a_turn_that_panics_tears_that_profile_down_and_the_others_take_theirs`; `osmena_shell::boundary::tests::the_first_fault_reopens_and_a_second_within_a_minute_stays_closed`; scripted `panic`: "panic: the run log says the profile \"diagnostics\" was reopened"; hand: not yet performed (step 12) | pass (test, scripted); by hand: not checked |
| AC6.2 | A second panic within a minute: the profile stays closed; the last one open exits with a failure code | Test (Phase 6: the boundary) | `osmena_shell::boundary::tests::the_first_fault_reopens_and_a_second_within_a_minute_stays_closed`; `osmena_shell::boundary::tests::with_nothing_open_and_nothing_to_reopen_the_browser_fails`; `osmena_shell::boundary::tests::a_fault_whose_reopening_faults_with_no_other_profile_leaves_the_browser_to_fail` | pass (test) for the stays-closed half and for the verdict `Outcome::Fail` when nothing is left; the verdict's exit code (`Shell::failed`, `ExitCode::FAILURE` in `lib.rs`): no test, not checked |
| AC6.3 | Nautilus: a panic in a CEF handler is contained, with a report and an engine error | Test (Phase 7: the guard) | `nautilus_engine::guard::tests::a_panicking_body_answers_the_default_and_the_next_call_runs` | pass (test) |
| AC6.4 | Nautilus: every method of every `wrap_*!` handler is under the guard, and a test says so | Test (Phase 7: the source rule) | `nautilus_engine::guard::source_rule::every_handler_method_runs_under_the_guard` | pass (test) |
| AC6.5 | After a contained panic in `Engine::spin`, later spins pump | Test (Phase 7: the `spinning` guard); Scripted `panic` (the browser goes on to `--exit-after`) | `nautilus_engine::engine::tests::a_panic_inside_a_spin_leaves_the_next_spin_free_to_pump`; scripted `panic`: "panic: the browser went on to its --exit-after" | pass (test, scripted) |
| AC6.6 | "Not responding" after 15 s, with Wait and Stop | Test (Phase 6: `apply`, `dispatch`, the bar in the rig); Hand steps 9, 10 | `osmena_core::event::tests::the_engines_word_sets_and_clears_an_unresponsive_tab`; `osmena_chrome::chrome::diagnostics_tests::an_unresponsive_active_tab_shows_the_bar_and_another_tabs_does_not`; `osmena_chrome::chrome::diagnostics_tests::the_bar_goes_when_the_page_answers_again`; `osmena_chrome::chrome::diagnostics_tests::wait_and_stop_answer_for_the_tab_and_the_bar_goes`; hand: not yet performed (steps 9, 10) | pass (test); by hand: not checked |
| AC6.7 | An engine with none of the new methods builds and behaves as before | Nautilus as it was before its own diagnostics commits, built against this osmena before osmena's push | no stand-in engine or host in either repository; the only evidence is that the four methods are defaulted (`osmena-engine/src/lib.rs`: `Engine::diagnose`, `TabHost::diagnose`, `TabHost::reset_input`, `TabHost::end_unresponsive`) | not checked |

### diagnostics.AC7: On the Mac, end to end

| Criterion | What it says | Expected check | Checked by | Result |
|---|---|---|---|---|
| AC7.1 | A wedge induced, the panel opened by its command, a report saved that lists the healing incident | Scripted `wedge` | scripted `wedge` (fault `wedge@4,show@8,save@10`): "wedge: 'Save report' wrote a requested report", "wedge: the saved report lists the incident that healed the wedge", "wedge: the listed incident has its button, side and view". The `show` step has no PASS line of its own | pass (scripted) |
| AC7.2 | An induced panic leaves a report and a clean exit at `--exit-after` | Scripted `panic` | scripted `panic`: "panic: a panic report was written", "panic: the report has the backtrace and the phase of the main thread", "panic: the browser went on to its --exit-after", "panic: exit status 0" | pass (scripted) |
| AC7.3 | A 20 s block: a hang report before it ends, both samples by the exit | Scripted `block` | scripted `block`: "block: the hang report is written before the block can end", "block: both samples are on disk by the exit", "block: the report has the phase and both samples' stacks" | pass (scripted) |
| AC7.4 | `kill -9`: a post-mortem within 30 s with no new start | Scripted `kill` | scripted `kill`: "kill: a post-mortem was written within 30 s" (it appeared 10.2 s after the kill), "kill: the browser was not started again" | pass (scripted) |

## The hand checklist

The checks a person makes by hand, in the Mac's real windows. Each step says what to do, what to see, and what to read afterwards. Steps 1 to 11 are one session with the plain bundle, which stays open between them. Step 12 is a second session with the bundle built with test hooks.

Setup. `<scratch>` is a scratch directory the person chooses; write its absolute path out in every command. From the Nautilus checkout:

```bash
mkdir -p "<scratch>/diag-hand/data"
```

Save this as `<scratch>/diag-hand/keys.html`, a page that takes every key:

```html
<!doctype html>
<meta charset="utf-8">
<title>Takes every key</title>
<body style="font: 16px system-ui; margin: 3em">
<h1>This page cancels every key</h1>
<p>Click here first so the page has the keyboard. Keys seen: <b id="n">0</b></p>
<p id="last"></p>
<textarea rows="4" cols="50" placeholder="a field, for the focus"></textarea>
<script>
  let n = 0;
  addEventListener("keydown", (e) => {
    e.preventDefault();
    e.stopPropagation();
    n += 1;
    document.getElementById("n").textContent = n;
    document.getElementById("last").textContent =
      "last: " + (e.metaKey ? "Cmd+" : "") + (e.ctrlKey ? "Ctrl+" : "") +
      (e.altKey ? "Opt+" : "") + (e.shiftKey ? "Shift+" : "") + e.code;
  }, true);
</script>
```

The plain bundle, `target/release/Nautilus.app/Contents/MacOS/Nautilus` (steps 1 to 11), built with `cargo xtask bundle-mac`:

```bash
RUST_LOG=info,nautilus_engine=debug \
  target/release/Nautilus.app/Contents/MacOS/Nautilus \
  --data-dir "<scratch>/diag-hand/data" --profile hand \
  "file://<scratch>/diag-hand/keys.html" https://example.com/ https://example.org/
```

The test-hooks bundle, `target/release/Nautilus-hooks.app/Contents/MacOS/Nautilus` (step 12), built with `cargo xtask bundle-mac --features test-hooks` and kept apart from the plain one:

```bash
RUST_LOG=info OSMENA_TEST_FAULT=panic@12 \
  target/release/Nautilus-hooks.app/Contents/MacOS/Nautilus \
  --data-dir "<scratch>/diag-hand/data" --profile hand
```

In every step, `D` is `<scratch>/diag-hand/data/Nautilus/diagnostics`, and "the run log" is the newest `D/run-*.log`. Find lines with grep; do not read the whole log.

**Session A: the plain bundle (steps 1 to 11)**

1. **The chord on a page that takes every key (AC4.1, AC4.2).**
   Do: on the "Takes every key" tab, click the page and type a few letters (the counter rises). Press Shift+Opt+Cmd+D.
   See: the Diagnostics panel opens over the window. The page's counter did not rise for the D, and its "last:" line does not read `Cmd+Opt+Shift+KeyD`. Press the chord again: the panel closes.
   Then read: the run log has the line `command ShowDiagnostics` twice under the source `profile:hand`. Commands are logged by the profile that ran them; on macOS this chord arrives through the menu bar, so no key line precedes it. The log has no line that names an unmodified key (AC1.4): `grep -n "command ShowDiagnostics" <run log>`.

2. **The chord can be changed (AC4.1).**
   Do: Cmd+, for the settings window; in the shortcut editor, find the row "Diagnostics".
   See: the row exists and shows Shift+Opt+Cmd+D. Changing it is optional; if it is changed, change it back.

3. **The panel without the pointer (AC4.3, AC4.8).**
   Do: move the pointer off the window and leave it there for this step. Open the panel with the chord. Press Down several times, End, Home, Page Down and Page Up; press Enter on a section heading, then again; type a letter that is no action (X).
   See: the focused row moves and stays visible; Enter opens and closes a section. Nothing reaches the page behind: its counter did not rise while the panel was open. Escape closes the panel.

4. **The four actions (AC4.4, AC4.5).**
   Do: with the panel open, move the pointer over the window, click twice anywhere and scroll a little (the pointer test). Press S, then C, then O.
   See: the pointer test's counts of moves, presses and wheel steps rose, with what the system reports of the pointer beside them. After S the panel shows a path ending in `-requested.md`. After C nothing visible is required. After O a Finder window opens on the `diagnostics` folder.
   Then read: `ls D` shows a `<stamp>-requested.md`. Its sections are in the order of AC2.1 (what happened, findings, earlier incidents, snapshot, journal tail, log tail, system reports), and its snapshot carries the pointer test's counts. Run `pbpaste | head -5` in a terminal straight after S (it shows the path) and after C (it shows the report's first lines).

5. **Reset input (AC5.7).**
   Do: with the panel open, press R.
   See: the panel stays open (the reset leaves it and any prompt alone) and still answers its keys. The window answers the pointer and the keys afterwards.
   Then read: `ls D` shows a `<stamp>-input-wedge.md` written by R, outside the limit of one a minute. The run log has `command ResetInput` and `action ResetInput` under `profile:hand`, and the incident line `input-wedge input reset on request`: `grep -n -E "ResetInput|input reset on request" <run log>`.

6. **Full screen (AC4.6, AC5.4).**
   Do: enter full screen (Ctrl+Cmd+F or the green button); press the chord; press Escape; press Cmd+T.
   See: the panel is drawn in full screen and answers its keys. The Launch Panel is drawn in full screen, takes typing and closes on Escape. Leave full screen.

7. **The two menus (AC4.7).**
   Do: open the View menu in the menu bar, then the window menu (the "☰" button at the toolbar's right end).
   See: each has "Diagnostics" with Shift+Opt+Cmd+D beside it. Picking it from either opens the panel.

8. **A right-click menu, then a tab switch (AC5.1, AC5.2, AC1.1).**
   Do: on the example.com tab, right-click the page. When the menu shows, press Escape (or click away) to dismiss it without a pick. Click the example.org tab, then click a link or a blank spot on that page, then click back on the first tab. Do it a second time, this time picking "Reload" from the menu.
   See: after the menu, the first click anywhere does what a click should: the tab switches on the first click, and the page takes the click. Nothing is stuck.
   Then read: in the run log under the window's source (`window:1`), for each of the two right clicks, in order: the press (`press Right (x, y) -> page tab <n>`), `menu open (page)`, `menu closed (page): nothing picked` (the second time it names the command picked), and then either `release Right (x, y) -> page tab <n>` or the line `release Right for the page was taken by a menu or a dialog (after the page's menu): released in view <n>`. Record which of the two it was. On macOS the page's menu opens on the press and the menu takes the release, so the second is the expected one; it is a line of the run log and no incident, and no `<stamp>-input-wedge.md` is written for it (from osmena `edf283b` and Nautilus build 111; before them, and in Nautilus build 109, each such menu was an `input-wedge` incident). If neither follows the menu's closing, or an `input-wedge capture kept Right` incident does, stop and report it. Grep: `grep -n -E "press Right|release Right|menu (open|closed)|capture kept" <run log>`.

9. **A page that stops responding: Wait (AC6.6).**
   Do: on the example.org tab, open the developer tools' console (right-click, Inspect) and run `while(true){}`. Wait about 20 seconds, clicking once on the page meanwhile (Chromium counts from input it cannot deliver).
   See: a bar under the toolbar on that tab reading "This page isn't responding.", with Wait and Stop. The other tabs and the toolbar still answer. Click Wait: the bar goes and comes back about 15 seconds later while the loop still runs.
   Then read: the run log has the incident line `tab-unresponsive tab <n> (https://example.org/) has stopped responding`, and `D` has a `<stamp>-tab-unresponsive.md`. A second bar within the minute adds an incident line and no second file.

10. **A page that stops responding: Stop (AC6.6, AC3.10).**
    Do: with the bar showing, click Stop.
    See: the crash panel with Reload replaces the page. Reload brings the page back, and no bar remains.
    Then read: `command EndUnresponsive` under `profile:hand`, then an incident line beginning `tab-crashed` in the run log, and a `<stamp>-tab-crashed.md` in `D`.

11. **A clean quit (AC3.9, AC1.1).**
    Do: Cmd+Q.
    See: the browser quits at once.
    Then read: the run log's last line is `# clean exit`; `ls D | grep post-mortem` prints nothing; `pgrep -fl diagnostics-watcher` prints nothing (the watcher went with the browser).

**Session B: the test-hooks bundle (step 12)**

12. **A profile reopened after a panic, with its tabs (AC6.1).**
    Do: start the test-hooks launch line above and watch the window. Do nothing for 15 seconds; then use the window (switch tabs, type an address); then Cmd+Q. Run `echo $?` straight after the browser exits.
    See: about 12 seconds in, the window closes and opens again by itself with the same three tabs (the session of steps 1 to 11, restored). The status area reads "This profile was restarted after a fault. A report was saved: <path>". The browser goes on working and quits cleanly.
    Then read: `D` has a `<stamp>-panic.md` with the message (`TEST HOOK: an induced panic`), the place, a backtrace, and the line `Phase of the main thread: <phase>`. The run log has, in order, `test fault Panic` under `shell`, the `panic` incident line naming that file, and `profile "hand" faulted: …` and `profile "hand" reopened` under `shell`; it ends with `# clean exit`. The `TEST HOOK` lines are in the terminal's output and in the run log's `log` lines. The exit status is 0.
    If the profile does not reopen, record exactly what happened and what the panic report and the run log say. That is a defect to fix, not one to note and pass over: Chromium may refuse the request context so soon after its close.

After the steps, the owner is asked whether anything odd happened that the list did not ask about; the answer is recorded verbatim.

## By hand: what the owner saw

One row per step of the hand checklist, in order. It was given to the owner on 2026-12-03. No step has been performed.

| Step | Performed | What the owner saw | What the files show |
|---|---|---|---|
| 1 (the chord on a page that takes every key) | no (as of 2026-12-03) | — | — |
| 2 (the chord can be changed) | no (as of 2026-12-03) | — | — |
| 3 (the panel without the pointer) | no (as of 2026-12-03) | — | — |
| 4 (the four actions) | no (as of 2026-12-03) | — | — |
| 5 (Reset input) | no (as of 2026-12-03) | — | — |
| 6 (full screen) | no (as of 2026-12-03) | — | — |
| 7 (the two menus) | no (as of 2026-12-03) | — | — |
| 8 (a right-click menu, then a tab switch) | no (as of 2026-12-03) | — | — |
| 9 (a page that stops responding: Wait) | no (as of 2026-12-03) | — | — |
| 10 (a page that stops responding: Stop) | no (as of 2026-12-03) | — | — |
| 11 (a clean quit) | no (as of 2026-12-03) | — | — |
| 12 (a profile reopened after a panic, with its tabs; test-hooks bundle) | no (as of 2026-12-03) | — | — |

Anything odd beyond the list: not asked yet.

## The run log's size

No session with a person at the keyboard has been measured; the hand session has not been performed. Measured on 2026-12-03 instead:

- **Plain bundle, 90 s, four busy sites** (a Wikipedia article, Hacker News, YouTube, GitHub's explore page), no extension, nobody at the keyboard, default `RUST_LOG`: run log 15,864 bytes in 306 lines. 145 of the lines begin with a time stamp (68 from the profile, 72 from the source `log`, 4 from `shell`, 1 from `window:1`): 134 of them in the first 10 s, 11 in the last second (the quit), none between them. The other 161 lines begin with `#`: the two header lines, two snapshots of 79 lines each and `# clean exit`. The 72 `log` lines are 7,440 bytes, 59 of them the engine's DEBUG lines (target `nautilus_engine`). Steady browsing wrote nothing in its quiet stretch.
- **Extension stress, 160 s** (`ci/side-panel/run.sh pump` on the test-hooks bundle, a test extension hammering the bridge): run log 64,512 bytes in 694 lines, about 4.3 lines a second and about 1.45 MB an hour. 54,393 bytes (84%) from `log`. By target: 209 DEBUG `nautilus_engine::bridge::relay`, 106 DEBUG `nautilus_engine::bridge::hub`, 35 INFO `bridge::relay`, 32 DEBUG `extensions::native`.
- **Cost of a write:** one unbuffered append of 160 bytes on this disk: median 0.96 µs, mean 1.23 µs, 99.9th percentile 15.9 µs, worst of 200,000 3.4 ms. The run log does no `fsync` (one `write_all` per line). Formatting and `scrub` per line were not timed.
- **Bound:** `PART_CAP` 16 MiB, two parts a run, five runs kept: about 160 MiB of run logs at most.

Against "a few megabytes a day": ordinary browsing is far under it; an extension that talks constantly could reach 10 to 15 MB in a long day, so this is a thing to watch. The place to change it would be the recorder's rule for the bridge's two debug targets (`osmena-shell/src/diagnostics/logger.rs`, `records`). Not measured: a real extension in a real session; a session by hand.

## Not checked, and why

- Windows: built, unit-tested and packaged by CI only (osmena run 47146449406; Nautilus run 47155479140). Nobody ran a browser there: the watcher's start outside the job object is held by its unit test alone; no hang stacks, no system buttons or windows there by design.
- Linux: nothing run.
- Paladin: not built against this revision; its pin is behind. It gets the journal, reports, panel, watchdog and the profile boundary at its next pin bump, with no log, no watcher and no engine facts.
- AC5.1 and AC5.2 say a capture ended this way is recorded "with an incident". By the owner's decision of 2026-12-03 a release that a native menu or a dialog took is a line of the run log and no incident (`osmena_shell::window::taken_tests::a_menu_that_returned_while_the_capture_stood_took_its_release`), since every right-click menu ends that way; a capture released with no menu or dialog during its hold is an incident as the criteria say.
- AC5.2 for a menu, after the menu closes: no test by name covers the journal after a native menu returns; the pure reconciliation tests hold the rest, and hand step 8 has not been performed. For a system dialog (a file dialog, the microphone question): the reconciliation after a dialog shares its code with the one after a menu; no dialog was held open over a pressed button.
- AC4.4: the panel's actions are tested as commands, and the scripted `wedge` launch saw Save's report; the shell's copy to the clipboard and its opening of the folder (`app.rs`, the `CopyDiagnosticReport` and `RevealDiagnostics` arms) have no test: not checked.
- AC5.1: the scripted `wedge` check passed with its bound of 6000 ms, not the one second the criterion names; no test by name fixes the one-second figure: not checked.
- AC3.5 and AC3.6 in a real run: no menu was held open for a minute and no sleep was tried; the judge's tests hold them.
- AC6.2's exit code: the verdict `Outcome::Fail` for the last profile is tested (`osmena_shell::boundary::tests::with_nothing_open_and_nothing_to_reopen_the_browser_fails`, `osmena_shell::boundary::tests::a_fault_whose_reopening_faults_with_no_other_profile_leaves_the_browser_to_fail`); the step from that verdict to the process's failure code (`Shell::failed` in `shell.rs`, `ExitCode::FAILURE` in `lib.rs`) has no test: not checked.
- AC6.7: an engine with none of the new methods; no test found by name, and no record of the build that Phase 6 Task 9 called for. Not checked.
- AC3.10's event-to-report wiring for its three kinds: the recorder's tests cover the tab-crashed and engine-error reports and the per-minute limit, the unresponsive incident's line is tested, and no test holds the shell's turning of a crashed tab, an engine error or an unresponsive page into a report (`app.rs`, `trouble` and the `TabUnresponsive` arm): not checked.
- A real `pointer-starved` wedge: the cause is unknown and cannot be induced; the check is held by its unit tests.
- A native crash with an `.ips` file from the system: the reader is tested against a recorded file; no crash was induced.
- Hand steps not yet performed, by number: 1 to 12 (the twelve steps of the hand checklist). The criteria whose hand part waits on them: AC1.1, AC1.4, AC2.1, AC3.9, AC3.10, AC4.1 to AC4.8, AC5.1, AC5.2, AC5.4, AC5.7, AC6.1, AC6.6.
- Criteria with a part that no test holds: AC3.10's event-to-report wiring for its three kinds, AC4.4's copy to the clipboard and opening of the folder, AC5.1's one-second figure, AC5.2's reconciliation after a menu and AC6.2's exit code (each a part of its criterion, listed above); AC6.7 (not checked at all).
- From earlier scripted runs of 2026-12-03 (osmena `CLAUDE.md`, "Seen in a browser since"): a profile reopened 34 ms after an induced panic; an induced wedge healed after 153 ms. From this run: the hang report was on disk before the 20 s block ended (`block: the hang report is written before the block can end`); the post-mortem appeared 10.2 s after `kill -9` (`kill: the post-mortem appeared 10.2 s after the kill`).

# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0-pre.2](https://github.com/upwell-rs/aquifer/compare/v0.1.0-pre.1...v0.1.0-pre.2) - 2026-12-24

### Other

- *(format)* [**breaking**] render and edit config through upwell-format (upwell-rs/upwell#523) ([#112](https://github.com/upwell-rs/aquifer/pull/112))
- *(format)* [**breaking**] parse config through upwell-format ([#523](https://github.com/upwell-rs/aquifer/pull/523)) ([#109](https://github.com/upwell-rs/aquifer/pull/109))
- *(reload)* [**breaking**] Secret and Live come from upwell-secret and upwell-live (upwell#523) ([#108](https://github.com/upwell-rs/aquifer/pull/108))

## [0.1.0-pre.1](https://github.com/upwell-rs/aquifer/compare/v0.0.0...v0.1.0-pre.1) - 2026-12-07

### Added

- *(validate)* opt-in validation through vetter with #[config(validate)] ([#93](https://github.com/upwell-rs/aquifer/pull/93)) ([#102](https://github.com/upwell-rs/aquifer/pull/102))
- *(embed)* aquifer::defaults!, a base config file parsed at compile time ([#88](https://github.com/upwell-rs/aquifer/pull/88)) ([#99](https://github.com/upwell-rs/aquifer/pull/99))
- *(defaults)* [**breaking**] a base defaults slot under every source, checked against bound types ([#88](https://github.com/upwell-rs/aquifer/pull/88)) ([#98](https://github.com/upwell-rs/aquifer/pull/98))
- *(codec)* serde-blanket, a Codec for every Deserialize type ([#5](https://github.com/upwell-rs/aquifer/pull/5)) ([#86](https://github.com/upwell-rs/aquifer/pull/86))
- *(codec)* [**breaking**] Config and Codec replace ConfigProperties and serde read bounds ([#5](https://github.com/upwell-rs/aquifer/pull/5)) ([#85](https://github.com/upwell-rs/aquifer/pull/85))
- *(codec)* Codec, ConfigReader and Resolve beside serde ([#5](https://github.com/upwell-rs/aquifer/pull/5)) ([#77](https://github.com/upwell-rs/aquifer/pull/77))
- *(format)* preserve TOML, JSON, JSON5 and YAML on write ([#65](https://github.com/upwell-rs/aquifer/pull/65)) ([#84](https://github.com/upwell-rs/aquifer/pull/84))
- *(format)* preserve RON on write ([#65](https://github.com/upwell-rs/aquifer/pull/65)) ([#83](https://github.com/upwell-rs/aquifer/pull/83))
- *(reload)* edit and write back through the reloader ([#65](https://github.com/upwell-rs/aquifer/pull/65)) ([#82](https://github.com/upwell-rs/aquifer/pull/82))
- *(write)* FileEdit, the checked edit recorder for one config file ([#65](https://github.com/upwell-rs/aquifer/pull/65)) ([#80](https://github.com/upwell-rs/aquifer/pull/80))
- *(format)* Edit, EditSet and whole-document rewrites for every format ([#65](https://github.com/upwell-rs/aquifer/pull/65)) ([#79](https://github.com/upwell-rs/aquifer/pull/79))
- *(sources)* writable sources and write targets ([#65](https://github.com/upwell-rs/aquifer/pull/65)) ([#78](https://github.com/upwell-rs/aquifer/pull/78))
- *(config)* [**breaking**] fill nested sections' defaults with #[config(nested)] ([#67](https://github.com/upwell-rs/aquifer/pull/67)) ([#73](https://github.com/upwell-rs/aquifer/pull/73))
- *(secrets)* Secret<T> and no plaintext resolved values ([#9](https://github.com/upwell-rs/aquifer/pull/9)) ([#57](https://github.com/upwell-rs/aquifer/pull/57))
- *(format)* render config trees back to text ([#2](https://github.com/upwell-rs/aquifer/pull/2)) ([#56](https://github.com/upwell-rs/aquifer/pull/56))
- *(sources)* an environment-variable layer and builder shorthands ([#12](https://github.com/upwell-rs/aquifer/pull/12)) ([#55](https://github.com/upwell-rs/aquifer/pull/55))
- *(profiles)* includes as a dependency graph ([#4](https://github.com/upwell-rs/aquifer/pull/4)) ([#48](https://github.com/upwell-rs/aquifer/pull/48))
- *(profiles)* [**breaking**] ProfilePlan behind the profiles feature ([#4](https://github.com/upwell-rs/aquifer/pull/4)) ([#46](https://github.com/upwell-rs/aquifer/pull/46))
- *(reload)* [**breaking**] origins and watch hints from plans (#3, #7) ([#45](https://github.com/upwell-rs/aquifer/pull/45))
- *(sources)* composition plans and the manager builder, over a static set (#3, #4) ([#51](https://github.com/upwell-rs/aquifer/pull/51))
- *(sources)* [**breaking**] public sources and the engine API, over a static format set ([#3](https://github.com/upwell-rs/aquifer/pull/3)) ([#44](https://github.com/upwell-rs/aquifer/pull/44))
- *(format)* JSON, JSON5, RON and sonic-rs formats ([#2](https://github.com/upwell-rs/aquifer/pull/2)) ([#49](https://github.com/upwell-rs/aquifer/pull/49))
- *(format)* [**breaking**] static format sets and an open FormatId ([#2](https://github.com/upwell-rs/aquifer/pull/2)) ([#38](https://github.com/upwell-rs/aquifer/pull/38))
- *(tokio)* aquifer::tokio driver and Sighup ([#7](https://github.com/upwell-rs/aquifer/pull/7)) ([#34](https://github.com/upwell-rs/aquifer/pull/34))
- *(watch)* NotifyWatcher and Reloader::watch ([#7](https://github.com/upwell-rs/aquifer/pull/7)) ([#33](https://github.com/upwell-rs/aquifer/pull/33))
- *(reload)* [**breaking**] pluggable triggers and a synchronous driver ([#7](https://github.com/upwell-rs/aquifer/pull/7)) ([#30](https://github.com/upwell-rs/aquifer/pull/30))
- *(errors)* typed ProviderError and fallible Resolver ([#10](https://github.com/upwell-rs/aquifer/pull/10))
- *(derive)* add #[derive(Config)] with static schema consts
- *(config)* add ConfigPath and path-free declared APIs
- *(dirs)* load config from Directories and register the @ namespace
- *(dirs)* add Directories with static Native, Xdg and Rooted layouts
- *(reload)* add a framework-free Reloader with typed Live handles
- *(di)* add provider ordering and deferred primitives
- *(config)* select a default enum variant with #[default] (upwell-rs/upwell#8)
- *(macros)* replace #[derive(ConfigProperties)] with #[config] attribute

### Fixed

- *(config)* bind an absent section from an empty table ([#66](https://github.com/upwell-rs/aquifer/pull/66)) ([#71](https://github.com/upwell-rs/aquifer/pull/71))
- *(error)* [**breaking**] make ConfigError one pointer wide, io::Error-style ([#68](https://github.com/upwell-rs/aquifer/pull/68)) ([#70](https://github.com/upwell-rs/aquifer/pull/70))
- *(format)* parse errors never quote config text ([#58](https://github.com/upwell-rs/aquifer/pull/58)) ([#62](https://github.com/upwell-rs/aquifer/pull/62))
- *(reload)* follow up a failed reload whose watch hints changed ([#7](https://github.com/upwell-rs/aquifer/pull/7)) ([#53](https://github.com/upwell-rs/aquifer/pull/53))
- *(features)* build, lint and test without default features
- *(reload)* repeat the load's file search instead of replaying its files
- *(dirs)* address review of ensure and project names
- *(dirs)* reject foreign-owned ancestors and check relative paths from the root
- *(trigger)* build on Windows without the watch feature
- *(reload)* publish every binding's record on commit
- *(trigger)* run each triggered reload in its own task
- *(reload)* diff against the staged state, retry stale reloads, fill defaults in checks
- *(config)* allow stable clippy reload error
- *(runtime)* harden lifecycle, reloads, and filesystem safety (upwell-rs/upwell#85)
- *(review)* address PR upwell-rs/upwell#65 review findings

### Other

- *(value)* [**breaking**] aquifer-value, the value tree, templates and format parsers ([#88](https://github.com/upwell-rs/aquifer/pull/88)) ([#96](https://github.com/upwell-rs/aquifer/pull/96))
- *(format)* compile location_of only with a format that uses it ([#76](https://github.com/upwell-rs/aquifer/pull/76))
- *(deps)* update serde_json 1.0.154 to 1.0.157 for RUSTSEC-2026-0649 and -0650 ([#75](https://github.com/upwell-rs/aquifer/pull/75))
- *(deps)* update yanked pin-project-lite 0.2.18 to 0.2.19 ([#69](https://github.com/upwell-rs/aquifer/pull/69))
- *(watch)* hold a reload open across the burst so slow writes cannot split it ([#54](https://github.com/upwell-rs/aquifer/pull/54)) ([#63](https://github.com/upwell-rs/aquifer/pull/63))
- *(release)* let release-plz generate the changelog from commits ([#59](https://github.com/upwell-rs/aquifer/pull/59))
- *(manager)* split the manager module (move only) ([#42](https://github.com/upwell-rs/aquifer/pull/42))
- *(sources)* Files, FilePattern and a private profile plan (#3, #4) ([#41](https://github.com/upwell-rs/aquifer/pull/41))
- *(sources)* a private plan engine ([#3](https://github.com/upwell-rs/aquifer/pull/3)) ([#39](https://github.com/upwell-rs/aquifer/pull/39))
- *(watch)* debounce the burst test past any burst a runner can stretch ([#47](https://github.com/upwell-rs/aquifer/pull/47))
- *(release)* release through release-flow from release branches ([#29](https://github.com/upwell-rs/aquifer/pull/29))
- run the no-parser from_str regression without TOML
- derive Config for every config type in aquifer's own tests
- *(derive)* pin derive diagnostics with trybuild
- *(dirs)* isolate libc and windows-sys calls behind safe sys wrappers
- [**breaking**] remove the upwell DI layer and dependencies
- pin loading and reload behaviour as a regression baseline
- address review on the workspace shell
- add cargo-deny and MSRV jobs
- add workspace tooling, agent docs and project plugins
- move the aquifer crate to the workspace root
- scaffold the aquifer workspace around the extracted config crate
- *(lints)* require an allow and a SAFETY note for every unsafe site
- *(di)* [**breaking**] store Arc handles without a second box
- [**breaking**] conditional components and transactional graph reconfiguration (upwell-rs/upwell#212)
- [**breaking**] generated application CLI and Upwell developer tooling (upwell-rs/upwell#161)
- establish nextest execution strategy
- release v0.19.0 (upwell-rs/upwell#109)
- release v0.16.0 (upwell-rs/upwell#89)
- release v0.12.0
- Added docs to all crates
- release v0.7.0 (upwell-rs/upwell#21)
- Feature/protocol agnostic (upwell-rs/upwell#20)
- Config hot-reloading: Live/Dep, mutable Cfg, two-phase reload, hooks, and triggers (upwell-rs/upwell#14)
- release v0.5.0 (upwell-rs/upwell#13)
- manager owns the config registry and seeds all defaults (fixes cross-path default references) (upwell-rs/upwell#12)
- release v0.4.0 (upwell-rs/upwell#11)
- directory-namespace ergonomics + tagged-enum defaults (upwell-rs/upwell#10)
- release v0.3.0 (upwell-rs/upwell#9)
- release v0.2.0 (upwell-rs/upwell#7)
- directory namespace, templated field defaults, enum support, app errors & unified logging (upwell-rs/upwell#6)
- release v0.1.1
- release v0.1.0
- add crate metadata and internal dep versions for publishing
- renamed the project to overseerd
- Address PR upwell-rs/upwell#1 review: correct parse-error variant and cap resolution depth
- Add configuration system and application directories

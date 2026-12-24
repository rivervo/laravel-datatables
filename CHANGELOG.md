# Changelog

All notable changes to this package are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## Unreleased

## 0.5.0 — 2026-12-24

- Requires laravel-rust 0.5 (`laravel-rust = "0.5"`). No code changes: the crate uses none of the APIs 0.5 changed; see the [laravel-rust upgrade guide](https://github.com/laravel/rust-framework/blob/v0.5.0/docs/upgrade.md) for the application side.

## 0.4.0 — 2026-12-17

- Requires laravel-rust 0.4 (no code changes). Applications on laravel-rust 0.3 stay on the previous release. Thanks @MElkmeshi, #1.
- Cargo.lock updated to the latest compatible dependencies.

## 0.3.0 — 2026-12-09

- Requires laravel-rust 0.3 (unified database API without sqlx; CSRF token mismatches answer `403`). Applications on laravel-rust 0.2 stay on the previous release.

## 0.2.0 — 2026-12-04

- Requires laravel-rust 0.2. Its `laravel::db::migrations!` macro is now declared at module level (`laravel::db::migrations!(fn migrations = "...");`), so applications on laravel-rust 0.1 stay on the previous release.

## 0.1.0 — 2026-12-02

First release.

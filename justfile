# List the recipes
default:
    @just --list

# Open a project, or start without one: just run my-song
run *args:
    cargo run --release -p vt-tui --bin vimtracker -- {{args}}

# The same on a build that's ready a few times sooner after an edit, its engine about 15% slower
dev *args:
    cargo run --profile fast -p vt-tui --bin vimtracker -- {{args}}

# Drive the release build in a kitty window of its own: just live start, keys, text, screen, stop
live *args:
    scripts/live.sh {{args}}

# Link the comparison harness's bridge into Ableton Live's User Library, for its devices as references
live-bridge-install:
    tools/compare/live/install.sh

# Remove the bridge's link from Ableton Live's User Library
live-bridge-uninstall:
    tools/compare/live/install.sh uninstall

# A riff played on Acid V in Live against ours: just take export riff, render-live riff, compare riff
[positional-arguments]
take *args:
    cargo build --release -q -p vt-tui --bin vimtracker --example take_song
    cd tools/compare && uv run take.py "$@"

# Write the tutorials' songs and the shipped patches again from their builders, after a change to the song format
tutorial-songs:
    VT_BLESS=1 cargo test -q -p vt-engine --test all tutorial_songs::each_tutorial_song

# Make the manual's screenshots of the interface, as SVGs in docs/manual/src/images
screenshots:
    cargo run --release -q -p vt-tui --example screenshots

# Build the manual into docs/manual/book
docs:
    mdbook build docs/manual

# Serve the manual, rebuilding as it changes: just docs-serve, then open the address it prints
docs-serve:
    mdbook serve docs/manual --open

# Cut the manual's Nerd Font down to the symbols in glyphs.rs, and write their paths for the screenshots
symbols-font:
    scripts/symbols-font.sh

# What each machine, filter, slot effect and mod slot costs to play, one track at a time, and a
# worst-case song: just costs, just costs effects worst, or just costs save folder for that song.
# just costs edits times one edit of a large song, and the engine taking its version
costs *args:
    cargo run --release -q -p vt-engine --example costs -- {{args}}

# cargo-nextest runs each test in a process of its own, as many at once as there are cores.
# `cargo test` runs one test binary at a time, and since each crate's integration tests became one
# binary (#719) it takes about a quarter longer than nextest, not three times as long.
#
# A crate's name runs its tests and those of the crates built on it, as a change to it can break
# them: model, engine, stretch, roto or tui. `changed` chooses the crates from the files changed
# since main, and runs nothing when none of them can move a test. `quick` leaves out the slowest
# tests, listed in .config/nextest.toml. They combine: just test quick changed. None of the
# crates has a doctest, so none are run (#1231).
#
# Run every test, or fewer: just test, just test tui, just test changed, just test quick
test *args:
    #!/usr/bin/env bash
    set -euo pipefail
    quick=""
    crates=""
    # A crate with every crate built on it.
    with_dependents() {
        case "$1" in
            model) echo "vt-model vt-engine vt-tui" ;;
            stretch) echo "vt-stretch vt-engine vt-tui" ;;
            engine) echo "vt-engine vt-tui" ;;
            roto) echo "vt-roto vt-tui" ;;
            tui) echo "vt-tui" ;;
        esac
    }
    for arg in {{args}}; do
        case "$arg" in
            quick) quick=1 ;;
            model | stretch | engine | roto | tui) crates="$crates $(with_dependents "$arg")" ;;
            changed)
                # Committed since main, changed in the working tree, and new files.
                base=$(git merge-base HEAD origin/main 2> /dev/null || git merge-base HEAD main)
                files=$({ git diff --name-only "$base"; git ls-files --others --exclude-standard; } | sort -u)
                [ -n "$files" ] || { echo "Nothing has changed since main."; exit 0; }
                crates="$crates none"
                while IFS= read -r file; do
                    case "$file" in
                        crates/vt-*/*)
                            name=${file#crates/vt-}
                            crates="$crates $(with_dependents "${name%%/*}")"
                            ;;
                        # The tests read the manual's songs and pages, and the tui's the compare tools.
                        docs/manual/*) crates="$crates vt-model vt-engine vt-tui" ;;
                        tools/*) crates="$crates vt-tui" ;;
                        # The manifests, the compiler, the tests' own settings and the samples.
                        Cargo.toml | Cargo.lock | rust-toolchain.toml | .cargo/* | .config/* | samples/*)
                            crates="$crates all"
                            ;;
                        # Nothing a test reads: the designs, the scripts, the justfile.
                        *) ;;
                    esac
                done <<< "$files"
                ;;
            *)
                echo "just test takes quick, changed, or a crate: model, engine, stretch, roto, tui. Not '$arg'."
                exit 2
                ;;
        esac
    done
    scope="--workspace"
    case " $crates " in
        *" all "*) ;;
        *" vt-"*)
            scope=""
            for crate in vt-model vt-stretch vt-engine vt-roto vt-tui; do
                case " $crates " in *" $crate "*) scope="${scope:+$scope }-p $crate" ;; esac
            done
            ;;
        *" none "*)
            echo "No test reads what's changed since main, so none are run."
            exit 0
            ;;
    esac
    named=${scope//-p /}
    echo "Testing${quick:+, without the slowest}: ${named/--workspace/every crate}"
    if command -v cargo-nextest > /dev/null; then
        cargo nextest run $scope --locked ${quick:+--profile quick}
    else
        echo "cargo-nextest isn't installed, so the tests run under cargo test, a binary at a time,"
        echo "and quick is every test. nextest takes about four fifths of the time:"
        echo "cargo install cargo-nextest --locked"
        cargo test $scope --locked --lib --bins --tests --examples
    fi

# Cargo never removes an old build, so `target` only grows: 40 GB by 2026-12-28, nearly all of it
# old builds of the workspace's own crates and their incremental state (#1232). cargo-sweep 0.8
# doesn't find them in the layout cargo 1.100 writes, so this goes by each build's newest file.
# The dependencies' builds are left, as each has only a few. A build removed that was still in
# use is made again by the next `cargo build`.
#
# Remove our crates' builds that nothing has written to for a week, or for so many days: just clean-stale 3
clean-stale days="7":
    #!/usr/bin/env bash
    set -euo pipefail
    shopt -s nullglob
    before=$(du -sh target | cut -f1)
    removed=0
    for build in target/*/build/vt-*/* target/*/incremental/*; do
        [ -d "$build" ] || continue
        if [ -z "$(find "$build" -type f -mtime -{{days}} -print -quit)" ]; then
            rm -rf "$build"
            removed=$((removed + 1))
        fi
    done
    echo "Removed $removed old builds: target was $before, and is now $(du -sh target | cut -f1)."

# What a pull request must pass before it merges, run here rather than on GitHub: formatting,
# clippy with warnings as errors, then every test
ci: && test
    cargo fmt --all --check
    cargo clippy --workspace --all-targets --locked -- -D warnings

# Show what the next release would add to the changelog
changelog-preview:
    git-cliff --unreleased

# Write CHANGELOG.md from the whole history
changelog-full:
    git-cliff -o CHANGELOG.md
    @echo "CHANGELOG.md updated"

# Print the version that `just bump` would choose (needs at least one vX.Y.Z tag)
next-version:
    @git-cliff --bumped-version

# For the first release give the version: `just bump 0.1.0`. Otherwise git-cliff picks it from
# the commit types since the last tag; give one yourself when that's wrong. Review with
# `git log --oneline -5`, then run `just release`.
#
# Set the version, write CHANGELOG.md, commit and tag, without pushing: just bump, or just bump 0.2.0
bump version="":
    #!/usr/bin/env bash
    set -euo pipefail

    if [ -n "$(git status --porcelain --untracked-files=no)" ]; then
        echo "ERROR: the working tree has changes. Commit or stash them first."
        exit 1
    fi

    if [ -n "{{version}}" ]; then
        NEXT="{{version}}"
        [[ "$NEXT" == v* ]] || NEXT="v$NEXT"
    else
        NEXT=$(git-cliff --bumped-version) || {
            echo ""
            echo "ERROR: could not work out the next version (no tags yet?)."
            echo "For the first release run:  just bump 0.1.0"
            exit 1
        }
    fi

    VER="${NEXT#v}"
    echo "Bumping to $NEXT"

    # The crates take their version from the workspace, so this sets all of them, and
    # Cargo.lock with them.
    cargo set-version --workspace "$VER"

    # --tag names the release that the unreleased commits belong to.
    git-cliff --tag "$NEXT" -o CHANGELOG.md

    git add Cargo.toml Cargo.lock CHANGELOG.md
    git commit -m "chore(release): $NEXT"
    git tag -a "$NEXT" -m "Release $NEXT"

    echo ""
    echo "Made the commit and tag $NEXT."
    echo "Review with:  git log --oneline -5"
    echo "Then run:     just release"

# Pushing the tag starts the binary builds, which attach to the release. The notes are
# written here because git-cliff's are better than GitHub's generated ones. Whichever of the
# two gets there second edits the release instead of failing.
#
# Push main and the tag, and make the GitHub release with the changelog as its notes
release:
    #!/usr/bin/env bash
    set -euo pipefail

    TAG=$(git describe --tags --exact-match 2>/dev/null) || {
        echo "ERROR: HEAD isn't on a tag. Run 'just bump' first."
        exit 1
    }

    git push origin HEAD
    git push origin "$TAG"

    # This release's section of the changelog, from the first group heading on. The version
    # heading is left out, because the release already has the version as its title.
    NOTES=$(git-cliff --latest --strip all | awk 'f || /^###/ { f = 1; print }')

    gh release create "$TAG" --title "Release $TAG" --notes "$NOTES" 2>/dev/null \
        || gh release edit "$TAG" --title "Release $TAG" --notes "$NOTES"

    echo "Released $TAG."
    echo "The binaries are building: gh run watch"

# Install the working tree's vimtracker into ~/.cargo/bin
install:
    cargo install --path crates/vt-tui --locked
    @echo "Now on PATH: $(vimtracker --version) at $(command -v vimtracker)"

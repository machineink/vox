Directory: `playbooks/`

# Playbook

* [Add an avatar](add-an-avatar.md) - Add an animal or creature avatar with the new-avatar skill: build it in build_animals.py, render and check both sheets, open an avatar pull request, and have it reviewed.
* [Author a prop](author-a-prop.md) - Write a recipe in source/props, build with vox-props, pass the vox-art checks and look at the thumbnail; the MagicaVoxel importer exists but no tool runs it yet.
* [Change the knowledge base](change-the-knowledge-base.md) - How to add or correct a note: search first, write with akb, cite a commit, then refresh the generated files and run the same check as CI.
* [Deploy vox.fail](deploy-vox-fail.md) - A v* tag runs release.yml, which builds one image and deploys the Worker and its container with wrangler; roll back with wrangler rollback or an older tag.
* [Measure performance](measure-performance.md) - loadtest.sh measures server cost with bots; perf_bench, topdown_bench and far_bench measure frame times with the real client, which needs a display and a GPU.
* [Merge a pull request](merge-a-pull-request.md) - Agents may merge their own pull request when every check is green, except changes to sign-in, secrets, CI or releases, which the owner reviews and merges.
* [Publish the official pack](publish-the-official-pack.md) - The owner builds and signs the vox pack offline with sign_official.sh, commits the signed manifest and new pack id, and uploads files, manifest and head to R2 in order.
* [Release Vox](release-vox.md) - A release is a merged pull request that raises the workspace version: CI passes on main, tag.yml tags it, and the deploy, Steam and server workflows run.
* [Run the quest acceptance and the walk gate](accept-the-m1-quest.md) - tools/dev/m1_accept.sh plays the Crypt quest as a signed-in player on a local rig, and walk_gate.sh measures how closely the server's walk follows a real client.
* [Run Vox locally](run-vox-locally.md) - Start the local worlds and the desktop client with tools/dev/play-local.sh, or run one program at a time; the script has no directory, so no accounts or dungeons.
* [Test and check a change](test-and-check-changes.md) - Run tests, clippy, the file budget, link and knowledge checks and the web app tests before a pull request; CI adds wasm and DLSS checks and the visual tests.
* [Track work](track-work.md) - GitHub issues record what people want, beads (bd) holds agent tasks and dependencies, and the knowledge base (akb) keeps what should survive; link them with gh- numbers.

# Build maintenance

- Check whether the SolidCraft fork needs an upstream sync at least once per
  calendar day while working on this build. At the first session of the day, run
  `python3 scripts/check-upstream-sync.py --output outputs/upstream-sync/latest.json`.
  Inspect the receipt timestamp before relying on an earlier check. A failed
  network request does not count as a successful check.
- Compare upstream `tangency-labs/solidcraft/main`, fork
  `caminers/solidcraftme/main`, and the pinned host in
  `integrations/solidcraft/receipt.json`. Report outstanding divergence and
  integration work. Check again before publishing a host update.
- Reconcile in an isolated checkout, retain upstream changes and our integration,
  run build/host checks, and update `crates/contracts/src/lib.rs::HOST_COMMIT`,
  the installer/generator archive pins, patch and receipt together.
  Never overwrite the integration by blindly replacing the host tree or lockfile.
- Review the second pin, `crates/analysis/src/native_prism.rs::SUPPORTED_HOST_COMMIT`,
  in every reconciliation. It qualifies the native geometry codec separately from
  the installed host. Move it only after re-qualifying native preparation against
  the new host. Changing either pin breaks preparation of retained captures from
  the old pin and their revision chain. Finish or recapture dependent native
  analysis evidence first.
- See `docs/upstream-sync-notes.md` for the maintenance record. The daily check is
  a working-session requirement; no unattended scheduler is installed.

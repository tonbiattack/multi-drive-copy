// Quint model of DriveFlow's copy-verify-recycle safety decision.
//
// Scope: the decision "may the source folder be moved to the Recycle Bin?".
// The model abstracts per-file copying into one outcome per destination drive.
//
// POLICY selects which retention rule the move guard uses. "strict" is the
// rule the implementation is supposed to follow; the other values are
// deliberately wrong variants used to show that the invariants below detect
// the corresponding bug (see guidelines: a violation model must be caught).
//
// Run (simulation):
//   quint typecheck specs/copy_safety.qnt
//   quint run specs/copy_safety_strict.qnt --max-steps 20 --max-samples 1000
//   quint run specs/copy_safety_strict.qnt --witnesses movedOnce
//
// Model check (bounded):
//   quint verify specs/copy_safety_strict.qnt --max-steps 16

module copySafety {
  /// Destinations the preset asks for (the drives that must hold a copy).
  const DESTINATIONS: Set[str]

  /// "strict" | "nameOnly" | "ignoreConnected" | "ignoreFailure" | "ignoreChange"
  const POLICY: str

  // phase: idle | copying | verified | failed | skipped | protected
  // evidence (only meaningful for skipped): unknown | identical | differs | unreadable
  type DestState = {
    connected: bool,
    phase: str,
    evidence: str,
    changed: bool,
  }

  var dst: str -> DestState
  // Snapshot of `dst` taken at the moment the source was moved. Safety is a
  // property of that decision, not of later states (a drive may be unplugged
  // after a perfectly justified move).
  var movedAt: str -> DestState
  var sourceMoved: bool
  var movedWhileCanceled: bool
  var canceled: bool

  /// A destination satisfies the retention requirement under the strict rule.
  pure def strictRetained(d: DestState): bool =
    d.connected and
    ((d.phase == "verified" and not(d.changed)) or
     (d.phase == "skipped" and d.evidence == "identical"))

  /// The rule the move guard actually applies, selected by POLICY.
  pure def retained(d: DestState): bool =
    if (POLICY == "nameOnly") d.phase == "skipped" and d.evidence == "unknown"
    else if (POLICY == "ignoreConnected") not(d.changed) and (d.phase == "verified" or (d.phase == "skipped" and d.evidence == "identical"))
    else if (POLICY == "ignoreFailure") d.phase == "failed" or strictRetained(d)
    else if (POLICY == "ignoreChange") d.connected and (d.phase == "verified" or (d.phase == "skipped" and d.evidence == "identical"))
    else strictRetained(d)

  pure def allRetained: bool =
    DESTINATIONS.forall(d => retained(dst.get(d)))

  pure def setPhase(d: DestState, phase: str): DestState =
    { ...d, phase: phase }

  pure def setEvidence(d: DestState, evidence: str): DestState =
    { ...d, evidence: evidence }

  pure def setConnected(d: DestState, connected: bool): DestState =
    { ...d, connected: connected }

  pure def setChanged(d: DestState, changed: bool): DestState =
    { ...d, changed: changed }

  action init: bool = all {
    dst' = DESTINATIONS.mapBy(d => {
      connected: true, phase: "idle", evidence: "unknown", changed: false
    }),
    movedAt' = DESTINATIONS.mapBy(d => {
      connected: true, phase: "idle", evidence: "unknown", changed: false
    }),
    sourceMoved' = false,
    movedWhileCanceled' = false,
    canceled' = false,
  }

  action startCopy(d: str): bool = all {
    dst.get(d).connected,
    dst.get(d).phase == "idle",
    dst' = dst.set(d, setPhase(dst.get(d), "copying")),
    sourceMoved' = sourceMoved,
    movedAt' = movedAt,
    movedWhileCanceled' = movedWhileCanceled,
    canceled' = canceled,
  }

  // A copy is verified only after the destination bytes were hashed.
  action copyVerified(d: str): bool = all {
    dst.get(d).phase == "copying",
    dst' = dst.set(d, setPhase(dst.get(d), "verified")),
    sourceMoved' = sourceMoved,
    movedAt' = movedAt,
    movedWhileCanceled' = movedWhileCanceled,
    canceled' = canceled,
  }

  action copyFailed(d: str): bool = all {
    dst.get(d).phase == "copying",
    dst' = dst.set(d, setPhase(dst.get(d), "failed")),
    sourceMoved' = sourceMoved,
    movedAt' = movedAt,
    movedWhileCanceled' = movedWhileCanceled,
    canceled' = canceled,
  }

  // The destination already has a same-named folder or ZIP. The name is the
  // only evidence at this point, which is exactly what must never justify a move.
  action skipByExistingName(d: str): bool = all {
    dst.get(d).connected,
    dst.get(d).phase == "idle",
    dst' = dst.set(d, setPhase(dst.get(d), "skipped")),
    sourceMoved' = sourceMoved,
    movedAt' = movedAt,
    movedWhileCanceled' = movedWhileCanceled,
    canceled' = canceled,
  }

  action evidenceIdentical(d: str): bool = all {
    dst.get(d).phase == "skipped",
    dst.get(d).evidence == "unknown",
    dst' = dst.set(d, setEvidence(dst.get(d), "identical")),
    sourceMoved' = sourceMoved,
    movedAt' = movedAt,
    movedWhileCanceled' = movedWhileCanceled,
    canceled' = canceled,
  }

  action evidenceDiffers(d: str): bool = all {
    dst.get(d).phase == "skipped",
    dst.get(d).evidence == "unknown",
    dst' = dst.set(d, setEvidence(dst.get(d), "differs")),
    sourceMoved' = sourceMoved,
    movedAt' = movedAt,
    movedWhileCanceled' = movedWhileCanceled,
    canceled' = canceled,
  }

  action evidenceUnreadable(d: str): bool = all {
    dst.get(d).phase == "skipped",
    dst.get(d).evidence == "unknown",
    dst' = dst.set(d, setEvidence(dst.get(d), "unreadable")),
    sourceMoved' = sourceMoved,
    movedAt' = movedAt,
    movedWhileCanceled' = movedWhileCanceled,
    canceled' = canceled,
  }

  // The destination file or ZIP is edited after it was verified.
  action mutateAfterVerify(d: str): bool = all {
    dst.get(d).phase == "verified",
    not(dst.get(d).changed),
    dst' = dst.set(d, setChanged(dst.get(d), true)),
    sourceMoved' = sourceMoved,
    movedAt' = movedAt,
    movedWhileCanceled' = movedWhileCanceled,
    canceled' = canceled,
  }

  action driveDisconnected(d: str): bool = all {
    dst.get(d).connected,
    dst' = dst.set(d, setConnected(dst.get(d), false)),
    sourceMoved' = sourceMoved,
    movedAt' = movedAt,
    movedWhileCanceled' = movedWhileCanceled,
    canceled' = canceled,
  }

  action driveConnected(d: str): bool = all {
    not(dst.get(d).connected),
    dst' = dst.set(d, setConnected(dst.get(d), true)),
    sourceMoved' = sourceMoved,
    movedAt' = movedAt,
    movedWhileCanceled' = movedWhileCanceled,
    canceled' = canceled,
  }

  // Retry after a failure or a refused skip comparison.
  action retry(d: str): bool = all {
    dst.get(d).phase == "failed" or dst.get(d).phase == "protected",
    dst' = dst.set(d, { ...dst.get(d), phase: "idle", evidence: "unknown" }),
    sourceMoved' = sourceMoved,
    movedAt' = movedAt,
    movedWhileCanceled' = movedWhileCanceled,
    canceled' = canceled,
  }

  action cancelRun: bool = all {
    not(canceled),
    dst' = dst,
    movedAt' = movedAt,
    sourceMoved' = sourceMoved,
    movedWhileCanceled' = movedWhileCanceled,
    canceled' = true,
  }

  action moveSource: bool = all {
    not(sourceMoved),
    not(canceled),
    allRetained,
    dst' = dst,
    movedAt' = dst,
    sourceMoved' = true,
    movedWhileCanceled' = canceled,
    canceled' = canceled,
  }

  action step: bool = {
    nondet d = DESTINATIONS.oneOf()
    any {
      startCopy(d),
      copyVerified(d),
      copyFailed(d),
      skipByExistingName(d),
      evidenceIdentical(d),
      evidenceDiffers(d),
      evidenceUnreadable(d),
      mutateAfterVerify(d),
      driveDisconnected(d),
      driveConnected(d),
      retry(d),
      cancelRun,
      moveSource,
    }
  }

  // ---------------------------------------------------------------------
  // Safety invariants. They read the snapshot taken by moveSource, so a
  // drive unplugged after the move cannot hide (or fake) a violation. A
  // violation means: the source was moved although the strict retention
  // rule was false at that moment.
  // ---------------------------------------------------------------------

  val moveJustified: bool =
    sourceMoved implies DESTINATIONS.forall(d => strictRetained(movedAt.get(d)))

  val moveRequiresIdentity: bool =
    sourceMoved implies DESTINATIONS.forall(d =>
      movedAt.get(d).phase != "skipped" or movedAt.get(d).evidence == "identical")

  val moveRequiresNoUnclassifiedSkip: bool =
    sourceMoved implies DESTINATIONS.forall(d =>
      movedAt.get(d).phase != "skipped" or movedAt.get(d).evidence != "unknown")

  val moveRequiresNoFailure: bool =
    sourceMoved implies DESTINATIONS.forall(d => movedAt.get(d).phase != "failed")

  val moveRequiresAllConnected: bool =
    sourceMoved implies DESTINATIONS.forall(d => movedAt.get(d).connected)

  val moveRequiresVerifiedNotChanged: bool =
    sourceMoved implies DESTINATIONS.forall(d =>
      movedAt.get(d).phase != "verified" or not(movedAt.get(d).changed))

  val moveRequiresNotCanceled: bool =
    sourceMoved implies not(movedWhileCanceled)
  // Witness: a fully satisfied run that actually moves the source.
  val movedOnce: bool = sourceMoved

  // Witness: a run with at least one skipped destination and a failure.
  val sawSkipAndFailure: bool =
    DESTINATIONS.exists(d => dst.get(d).phase == "skipped") and
    DESTINATIONS.exists(d => dst.get(d).phase == "failed")
}

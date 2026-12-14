// Concrete instance for quint run / quint verify.
// POLICY = "ignoreFailure".
module main {
  import copySafety(DESTINATIONS = Set("d1", "d2"), POLICY = "ignoreFailure").* from "./copy_safety"
}
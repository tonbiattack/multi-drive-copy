// Concrete instance for quint run / quint verify.
// POLICY = "ignoreConnected".
module main {
  import copySafety(DESTINATIONS = Set("d1", "d2"), POLICY = "ignoreConnected").* from "./copy_safety"
}
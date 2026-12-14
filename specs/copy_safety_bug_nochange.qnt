// Concrete instance for quint run / quint verify.
// POLICY = "ignoreChange".
module main {
  import copySafety(DESTINATIONS = Set("d1", "d2"), POLICY = "ignoreChange").* from "./copy_safety"
}
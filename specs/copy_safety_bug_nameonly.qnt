// Concrete instance for quint run / quint verify.
// POLICY = "nameOnly".
module main {
  import copySafety(DESTINATIONS = Set("d1", "d2"), POLICY = "nameOnly").* from "./copy_safety"
}
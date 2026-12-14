// Concrete instance for quint run / quint verify.
// POLICY = "strict".
module main {
  import copySafety(DESTINATIONS = Set("d1", "d2"), POLICY = "strict").* from "./copy_safety"
}
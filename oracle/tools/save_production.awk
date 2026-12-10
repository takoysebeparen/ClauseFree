# Reads a plain-text HOI4 save (settings.txt: save_as_binary=no) and prints every military production line:
#   <date> <TAG> <line id> produced=<x> active=<n> requested=<n> speed=<x> cost=<x> eff=<first> <second> ... <last>
# Only the first 3 and the last factory efficiencies are printed.
# Usage: awk -f oracle/tools/save_production.awk <save.hoi4>
# Black box: reads only the file the game wrote.

/^date="/ { date = $0; gsub(/date=|"/, "", date) }
/^countries=\{/ { in_countries = 1 }
in_countries && /^\t[A-Z0-9][A-Z0-9][A-Z0-9]=\{$/ { tag = substr($0, 2, 3) }
in_countries && /^\t\t\tmilitary_lines=\{/ { inl = 1; id = ""; produced = ""; active = ""; req = ""; speed = ""; cost = "" }
inl && /^\t\t\t\tid=\{/ { id = $0; gsub(/.*id=\{ id=| type=.*/, "", id) }
inl && /^\t\t\t\tproduced=/ { split($0, a, "="); produced = a[2] }
inl && /^\t\t\t\tactive_factories=/ { split($0, a, "="); active = a[2] }
inl && /^\t\t\t\trequested_factories=/ { split($0, a, "="); req = a[2] }
inl && /^\t\t\t\tspeed=/ { split($0, a, "="); speed = a[2] }
inl && /^\t\t\t\tcost=/ { split($0, a, "="); cost = a[2] }
inl && /^\t\t\t\tfactory_efficiencies=\{/ {
    getline line
    n = split(line, e, " ")
    printf "%s %s %s produced=%s active=%s requested=%s speed=%s cost=%s eff=%s %s %s %s\n", date, tag, id, produced, active, req, speed, cost, e[1], e[2], e[3], e[n]
    inl = 0
}

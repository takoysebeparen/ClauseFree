# Reads a plain-text HOI4 save (settings.txt: save_as_binary=no) and prints every land division's place and march:
#   <date> <TAG> <division id> location=<province> previous=<province> progress=<movement_progress> org=<x>
# Usage: awk -f oracle/tools/save_divisions.awk <save.hoi4>
# Black box: reads only the file the game wrote.

/^date="/ { date = $0; gsub(/date=|"/, "", date) }
/^countries=\{/ { in_countries = 1 }
in_countries && /^\t[A-Z0-9][A-Z0-9][A-Z0-9]=\{$/ { tag = substr($0, 2, 3) }
in_countries && /^\t\t\tdivision=\{$/ { ind = 1; id = ""; loc = ""; prev = ""; prog = ""; org = "" }
ind && id == "" && /^\t\t\t\tid=\{ id=/ { id = $0; gsub(/.*id=\{ id=| type=.*/, "", id) }
ind && /^\t\t\t\tprevious=/ { split($0, a, "="); prev = a[2] }
ind && /^\t\t\t\tmovement_progress=/ { split($0, a, "="); prog = a[2] }
ind && /^\t\t\t\tlocation=/ { split($0, a, "="); loc = a[2] }
ind && /^\t\t\t\torganisation=/ {
    split($0, a, "="); org = a[2]
    printf "%s %s %s location=%s previous=%s progress=%s org=%s\n", date, tag, id, loc, prev, prog, org
    ind = 0
}

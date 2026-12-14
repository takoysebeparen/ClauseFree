# Reads a plain-text HOI4 save (settings.txt: save_as_binary=no) and prints every land division's supply state:
#   <date> <TAG> <division id> location=<province> org=<x> strength=<x> supply=<army_current_supply_ratio> gain=<supply_gain> max=<max_supply>
# Usage: awk -f oracle/tools/save_supply.awk <save.hoi4>
# Black box: reads only the file the game wrote.

/^date="/ { date = $0; gsub(/date=|"/, "", date) }
/^countries=\{/ { in_countries = 1 }
in_countries && /^\t[A-Z0-9][A-Z0-9][A-Z0-9]=\{$/ { tag = substr($0, 2, 3) }
in_countries && /^\t\t\tdivision=\{$/ { ind = 1; id = ""; loc = ""; org = ""; str = ""; sup = ""; max = "" }
ind && id == "" && /^\t\t\t\tid=\{ id=/ { id = $0; gsub(/.*id=\{ id=| type=.*/, "", id) }
ind && /^\t\t\t\tlocation=/ { split($0, a, "="); loc = a[2] }
ind && /^\t\t\t\tmax_supply=/ { split($0, a, "="); max = a[2] }
ind && /^\t\t\t\torganisation=/ { split($0, a, "="); org = a[2] }
ind && /^\t\t\t\tstrength=/ { split($0, a, "="); str = a[2] }
ind && /^\t\t\t\tarmy_current_supply_ratio=/ { split($0, a, "="); sup = a[2] }
ind && /^\t\t\t\tsupply_gain=/ {
    split($0, a, "=")
    printf "%s %s %s location=%s org=%s strength=%s supply=%s gain=%s max=%s\n", date, tag, id, loc, org, str, sup, a[2], max
    ind = 0
}

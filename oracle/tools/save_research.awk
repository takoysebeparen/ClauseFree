# Reads a plain-text HOI4 save (settings.txt: save_as_binary=no) and prints, for every country, each technology in
# a research slot with its research points so far:
#   <date> <TAG> <technology> <research_points>
# Usage: awk -f oracle/tools/save_research.awk <save.hoi4>
# Black box: reads only the file the game wrote.

/^date="/ { date = $0; gsub(/date=|"/, "", date) }
/^countries=\{/ { in_countries = 1 }
in_countries && /^\t[A-Z0-9][A-Z0-9][A-Z0-9]=\{$/ { tag = substr($0, 2, 3); delete points; in_tech = 0; in_slots = 0 }
in_countries && /^\t\ttechnology=\{/ { in_tech = 1 }
in_tech && /^\t\t\t\t[a-z_0-9]+=\{$/ { cur = $0; gsub(/[\t={]/, "", cur) }
in_tech && /^\t\t\t\t\tresearch_points=/ { split($0, a, "="); points[cur] = a[2] }
in_tech && /^\t\t\tslots=\{/ { in_slots = 1; next }
in_slots && /^\t\t\t\t[a-z_0-9]+=\{/ { s = $0; gsub(/[\t={]/, "", s); print date, tag, s, (s in points ? points[s] : 0) }
in_slots && /^\t\t\t\}/ { in_slots = 0; in_tech = 0 }

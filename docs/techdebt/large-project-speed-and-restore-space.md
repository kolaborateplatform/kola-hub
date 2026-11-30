# No free space check on restore

Restore writes up to 50 GiB without first comparing that with the free disk space.

Done: the Clean and Slides file lists now register a folder's files in one transaction (`Project::register_files`).
Still one by one: the Dashboards and Docs lists, which other workers own, and `files_list` still reads saved steps per file.

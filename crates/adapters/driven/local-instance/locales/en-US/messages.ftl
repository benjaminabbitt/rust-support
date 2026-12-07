bad-name = { $name } is not a plain file name: a file of the instance is named in its directory, never by a path
same-name = the lock and the record are both named { $name }: they are two files
relative-dir = { $dir } is a relative path; the instance's directory is always an absolute one
publish = could not publish the record at { $path }: { $ext_err_txt }
held = the instance lock { $lock } is held by another process: another instance serves, or is starting, or is stopping
failed = the instance lock { $lock } could not be taken: { $ext_err_txt }
record-file-mode = the record file { $path } has mode { $mode }, wider than 600: another user may have written it, so it is not read; remove it or run chmod 600 on it
record-dir-mode = the directory { $path } has mode { $mode }, wider than 700: another user may have replaced the record in it, so it is not read; run chmod 700 on it

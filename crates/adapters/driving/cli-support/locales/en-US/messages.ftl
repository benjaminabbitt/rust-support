# Messages for the crate's errors. Each id is an error's code without the
# crate's name, which the build prefixes (coded_diagnostic::build); the
# variables are its args.

usage = { $ext_err_txt }{ $hint ->
   *[other] { "" }
 }
usage-fix = { $hint }

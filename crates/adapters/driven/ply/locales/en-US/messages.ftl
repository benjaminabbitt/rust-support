# Messages for the crate's errors. Each id is an error's code without the
# crate's name, which the build prefixes (coded_diagnostic::build); the
# variables are its args.

unregistered-overlay = the stack of the overlay { $overlay } names #{ $named }, which no overlay registered { $named } is
duplicate-overlay = the overlay { $overlay } is registered twice
bad-at = the overlay { $overlay } is placed at { $at }, which has { $segment }: only keys and the one-segment * are placed at
decode-failed = { $path }: { $reason } (layer { $layer })
decode-failed-at-mapping = { $path }: { $reason }
sourced-needs-leaf = { $path } is a mapping, which is made of several layers and has no one to say: a Sourced is asked of a scalar or a whole list
bad-path = the path { $path } is not one at byte { $at }: { $cause }
empty-virtual = the path { $path } has a # with no name after it at byte { $at }: a virtual segment is #name, and a key that starts with # is written quoted
overlay-registered-later = the stack of the overlay { $overlay } names #{ $named }, registered after it (or it): a stack reads only the overlays registered before it

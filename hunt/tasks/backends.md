First read /home/shaul/shall-hunt/tasks/common.md. Your NAME is backends. Other hunters already cover: new-user docs, interrupts/bad files, removal safety, transactions, parsing, shtar. Do not repeat them.

## Your area
Shall's src/backends/: for each shipped backend check the exact install/remove/upgrade/list/query command lines against how the real manager behaves (flags that do not exist, names not escaped or taken as options, missing -- , sudo, non-interactive flags, exit codes misread). Drive with stubs and read the stub log.

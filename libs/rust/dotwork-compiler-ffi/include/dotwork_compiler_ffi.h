#ifndef DOTWORK_COMPILER_FFI_H
#define DOTWORK_COMPILER_FFI_H

#ifdef __cplusplus
extern "C" {
#endif

void dotwork_compiler_string_free(char *ptr);
char *dotwork_compiler_compile_json(const char *request_json);
char *dotwork_compiler_check_json(const char *path);
char *dotwork_compiler_inspect_json(const char *path);

#ifdef __cplusplus
}
#endif

#endif /* DOTWORK_COMPILER_FFI_H */

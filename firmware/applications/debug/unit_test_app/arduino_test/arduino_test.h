/**
 * @file arduino_test.h
 * @brief Unit test registration for the Arduino compatibility shim
 */
#ifdef __cplusplus
extern "C" {
#endif
#ifdef TEST_FUNCTION_DECLS
int run_arduino_test(void);
#endif
#ifdef __cplusplus
}
#endif

#ifdef TEST_FUNCTION_REFS
run_arduino_test,
#endif

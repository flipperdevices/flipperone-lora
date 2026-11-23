/**
 * @file sx1262_test.h
 * @brief Test suite registration for the sx1262 tests
 */
/* deliberately no include guard: test_list.h includes this file twice, once
 * for the declaration and once for the callback table entry */

#ifdef TEST_FUNCTION_DECLS
extern int run_sx1262_test(void);
#endif

#ifdef TEST_FUNCTION_REFS
run_sx1262_test,
#endif

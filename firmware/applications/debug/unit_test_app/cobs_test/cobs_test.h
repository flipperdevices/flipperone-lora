/**
 * @file cobs_test.h
 * @brief Test suite registration for the cobs tests
 */
/* deliberately no include guard: test_list.h includes this file twice, once
 * for the declaration and once for the callback table entry */

#ifdef TEST_FUNCTION_DECLS
extern int run_cobs_test(void);
#endif

#ifdef TEST_FUNCTION_REFS
run_cobs_test,
#endif

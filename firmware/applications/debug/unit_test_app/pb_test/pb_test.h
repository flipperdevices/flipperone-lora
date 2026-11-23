/**
 * @file pb_test.h
 * @brief Test suite registration for the pb tests
 */
/* deliberately no include guard: test_list.h includes this file twice, once
 * for the declaration and once for the callback table entry */

#ifdef TEST_FUNCTION_DECLS
extern int run_pb_test(void);
#endif

#ifdef TEST_FUNCTION_REFS
run_pb_test,
#endif

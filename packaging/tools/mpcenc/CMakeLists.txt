# Builds only the Musepack SV8 encoder mpcenc from musepack_src_r475. The project's own CMake files
# no longer configure with current CMake and want libraries mpcenc does not use.
#
#   cmake -S packaging/tools/mpcenc -B build -DMPC_SRC=<musepack_src_r475>
cmake_minimum_required(VERSION 3.16)
project(mpcenc C)

if(NOT MPC_SRC)
  message(FATAL_ERROR "MPC_SRC must point to musepack_src_r475")
endif()

include(TestBigEndian)
test_big_endian(MPC_BIG)
if(MPC_BIG)
  add_compile_definitions(MPC_BIG_ENDIAN)
endif()
add_compile_definitions(FAST_MATH CVD_FASTLOG)
if(MSVC)
  add_compile_definitions(_CRT_SECURE_NO_WARNINGS)
  set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded")
else()
  # the 2011 sources define globals in headers
  add_compile_options(-O2 -fcommon -w)
endif()

include_directories(${MPC_SRC}/include ${MPC_SRC}/libmpcpsy ${MPC_SRC}/libmpcenc)

# bitstream.c names a table log2, which current C libraries declare as a function
file(READ ${MPC_SRC}/libmpcenc/bitstream.c BITSTREAM)
string(REGEX REPLACE "([^_a-z])log2\\[" "\\1mpc_log2_tab[" BITSTREAM "${BITSTREAM}")
file(WRITE ${CMAKE_BINARY_DIR}/bitstream.c "${BITSTREAM}")

add_executable(mpcenc
  ${MPC_SRC}/mpcenc/keyboard.c ${MPC_SRC}/mpcenc/mpcenc.c ${MPC_SRC}/mpcenc/pipeopen.c
  ${MPC_SRC}/mpcenc/stderr.c ${MPC_SRC}/mpcenc/wave_in.c ${MPC_SRC}/mpcenc/winmsg.c
  ${MPC_SRC}/common/tags.c ${MPC_SRC}/common/crc32.c ${MPC_SRC}/common/fastmath.c
  ${MPC_SRC}/libmpcenc/analy_filter.c ${CMAKE_BINARY_DIR}/bitstream.c ${MPC_SRC}/libmpcenc/encode_sv7.c
  ${MPC_SRC}/libmpcenc/huffsv7.c ${MPC_SRC}/libmpcenc/quant.c
  ${MPC_SRC}/libmpcpsy/ans.c ${MPC_SRC}/libmpcpsy/cvd.c ${MPC_SRC}/libmpcpsy/fft4g.c
  ${MPC_SRC}/libmpcpsy/fft_routines.c ${MPC_SRC}/libmpcpsy/profile.c ${MPC_SRC}/libmpcpsy/psy.c
  ${MPC_SRC}/libmpcpsy/psy_tab.c)

if(WIN32)
  target_link_libraries(mpcenc winmm)
else()
  target_link_libraries(mpcenc m)
endif()

/* asteria_engine.dll: Mozc の変換サーバーから呼ぶ文の選び直し(docs/adr/0093)。
 *
 * 文字列はすべて NUL 終端の UTF-8。関数はどのスレッドから呼んでもよい(中で専用のスレッドに渡す)。
 * Rust 側の異常は中で止め、失敗の値を返す。失敗したら Mozc は今の C++ の順のまま続ける。
 *
 * 版: ASTERIA_ENGINE_ABI_VERSION と asteria_engine_abi_version() が違えば使わない。
 */
#ifndef ASTERIA_ENGINE_H_
#define ASTERIA_ENGINE_H_

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define ASTERIA_ENGINE_ABI_VERSION 1u

/* 戻り値 */
#define ASTERIA_ENGINE_OK 0
#define ASTERIA_ENGINE_NOT_READY 1   /* まだ読み込み中 */
#define ASTERIA_ENGINE_FAILED 2      /* 読み込みに失敗した / 中で異常があった */
#define ASTERIA_ENGINE_TIMEOUT 3     /* 時間の上限を超えた(採点は打ち切った) */
#define ASTERIA_ENGINE_INVALID 4     /* 引数が不正(NULL、UTF-8 でない) */

/* 状態 */
#define ASTERIA_ENGINE_STATUS_LOADING 0
#define ASTERIA_ENGINE_STATUS_READY 1
#define ASTERIA_ENGINE_STATUS_FAILED 2

/* 候補の出どころ */
#define ASTERIA_ENGINE_SOURCE_LATTICE 0   /* Rust のラティス */
#define ASTERIA_ENGINE_SOURCE_EXTRA 1     /* 呼び出し側が渡した文 */
#define ASTERIA_ENGINE_SOURCE_GENERATED 2 /* AI が生成した文(読み全体で 1 文節) */
#define ASTERIA_ENGINE_SOURCE_CORRECTED 3 /* 打ち間違いを直した文(読みは直した読み、打った読み全体で 1 文節) */

/* AI の結果 */
#define ASTERIA_ENGINE_AI_RANKED 0
#define ASTERIA_ENGINE_AI_NO_SCORER 1
#define ASTERIA_ENGINE_AI_FAILED 2

typedef struct AsteriaEngine AsteriaEngine;
typedef struct AsteriaEngineResult AsteriaEngineResult;

/* 打ったキー 1 つ。key はキーが生んだ文字(ローマ字の 1 文字など)、time_ms は時刻(起点は任意)。 */
typedef struct AsteriaEngineKey {
  const char* key;
  uint64_t time_ms;
} AsteriaEngineKey;

/* 文節 1 つ。reading_chars は読みの文字数(Unicode のコードポイント数)。 */
typedef struct AsteriaEngineSegment {
  uint32_t reading_chars;
  const char* surface;
} AsteriaEngineSegment;

/* 呼び出し側が渡す文の候補(Mozc の文)。 */
typedef struct AsteriaEngineSentence {
  const AsteriaEngineSegment* segments;
  size_t segment_count;
} AsteriaEngineSentence;

/* 学習に渡す 1 文節。first は変換したときの第 1 候補、chosen は確定した表記。 */
typedef struct AsteriaEngineLearnSegment {
  const char* reading;
  const char* chosen;
  const char* first;
} AsteriaEngineLearnSegment;

uint32_t asteria_engine_abi_version(void);

/* 開く。読み込みは裏で行い、すぐ返る(状態は asteria_engine_status)。
 * dict_path: Rust の system.dict。model_dir: genmai・TinySwallow などの置き場。runtime_dir: llama.cpp の DLL の置き場
 * (NULL なら model_dir)。tier: "low" / "standard" / "high" / "unreal"(NULL なら standard)。gpu: 0 なら CPU。
 * history_path: 利用者の文脈の学習のファイル(NULL なら学習しない)。context_defaults: 0 以外なら同梱の手がかりを使う。
 * model_dir が NULL なら AI なし(ラティスの順だけ)。失敗したら NULL。 */
AsteriaEngine* asteria_engine_open(const char* dict_path, const char* model_dir,
                                   const char* runtime_dir, const char* tier, int gpu,
                                   const char* history_path, int context_defaults);

int asteria_engine_status(const AsteriaEngine* engine);

/* 文を選ぶ。reading はひらがなかカタカナ。left・following は前後の文(NULL 可)。
 * keys・extras は NULL / 0 件でよい。timeout_ms を超えたら ASTERIA_ENGINE_TIMEOUT。
 * 成功したら *out に結果を置く(asteria_engine_result_free で解放する)。 */
int asteria_engine_choose(AsteriaEngine* engine, const AsteriaEngineKey* keys, size_t key_count,
                          const char* reading, const char* left, const char* following,
                          const AsteriaEngineSentence* extras, size_t extra_count,
                          uint32_t timeout_ms, AsteriaEngineResult** out);

/* 結果を読む。i は候補の番号(良い順)、j は文節の番号。範囲の外は 0 / NULL。
 * 返す文字列は結果を解放するまで使える。 */
size_t asteria_engine_result_count(const AsteriaEngineResult* result);
int asteria_engine_result_ai(const AsteriaEngineResult* result);
int asteria_engine_result_source(const AsteriaEngineResult* result, size_t i);
const char* asteria_engine_result_reading(const AsteriaEngineResult* result, size_t i);
const char* asteria_engine_result_surface(const AsteriaEngineResult* result, size_t i);
size_t asteria_engine_result_segment_count(const AsteriaEngineResult* result, size_t i);
uint32_t asteria_engine_result_segment_reading_chars(const AsteriaEngineResult* result, size_t i,
                                                      size_t j);
const char* asteria_engine_result_segment_surface(const AsteriaEngineResult* result, size_t i,
                                                  size_t j);
void asteria_engine_result_free(AsteriaEngineResult* result);

/* 確定した結果を学習へ渡す(待たない)。reading は文全体の読み。 */
int asteria_engine_learn(AsteriaEngine* engine, const char* reading, const char* left,
                         const AsteriaEngineLearnSegment* segments, size_t segment_count);

/* 走っている採点を打ち切る。 */
void asteria_engine_cancel(AsteriaEngine* engine);

/* 思考時間(0 = 速い、1 = 標準、2 = じっくり。範囲の外は端に寄せる)。次の choose から効く。
 * 後から足した関数なので、呼ぶ側は無くても動くようにする(版は上げない)。 */
void asteria_engine_set_effort(AsteriaEngine* engine, int level);
/* 思考時間の目盛り(1〜8)。考える量と AI が作る文の本数の両方を決める。古い DLL にはない。 */
void asteria_engine_set_think_preset(AsteriaEngine* engine, int preset);
/* 打ち間違いの直しを入れる(0 以外)・切る(0)。古い DLL にはない。 */
void asteria_engine_set_typo_correction(AsteriaEngine* engine, int on);

/* 閉じる(走っている採点は打ち切る)。NULL は何もしない。 */
void asteria_engine_close(AsteriaEngine* engine);

#ifdef __cplusplus
}
#endif

#endif /* ASTERIA_ENGINE_H_ */

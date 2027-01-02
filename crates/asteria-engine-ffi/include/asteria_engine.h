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
#define ASTERIA_ENGINE_NO_AI 5       /* 文の自然さを比べる AI がない PC(find_miswritten だけが返す) */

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
typedef struct AsteriaEngineMiswritten AsteriaEngineMiswritten;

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

/* 書き終えた文 text(読み reading)の、変換の間違い(「機能は雨だった」の「機能」)を探す(docs/adr/0111)。left は前の文
 * (NULL 可)。走っている変換は止めず、終わるのを待つ。変換(asteria_engine_choose)が来たら譲って
 * ASTERIA_ENGINE_TIMEOUT を返すので、もう一度頼めばよい。ASTERIA_ENGINE_NO_AI は、何度頼んでも同じ。
 * 成功したら *out に結果を置く(間違いがなくても置く。asteria_engine_miswritten_free で解放する)。
 * 後から足した関数なので、呼ぶ側は無くても動くようにする(版は上げない)。miswritten_ で始まる関数も同じ。 */
int asteria_engine_find_miswritten(AsteriaEngine* engine, const char* left, const char* reading,
                                   const char* text, uint32_t timeout_ms,
                                   AsteriaEngineMiswritten** out);

/* 結果を読む。i は間違いの番号(前から順)。begin と length は text の中の場所(Unicode のコードポイント数)、right は正しい形。
 * 範囲の外は 0 / NULL。返す文字列は結果を解放するまで使える。 */
size_t asteria_engine_miswritten_count(const AsteriaEngineMiswritten* found);
uint32_t asteria_engine_miswritten_begin(const AsteriaEngineMiswritten* found, size_t i);
uint32_t asteria_engine_miswritten_length(const AsteriaEngineMiswritten* found, size_t i);
const char* asteria_engine_miswritten_right(const AsteriaEngineMiswritten* found, size_t i);
void asteria_engine_miswritten_free(AsteriaEngineMiswritten* found);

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
/* 入力がないときに GPU のモデルを外すまでの秒数(0 以下 = 外さない[既定]、1 以上 = その秒数で解放)。
 * open の前に engine = NULL で呼ぶと起動時の読み込みも省く。開いた engine に渡すと実行中に切り替わる。古い DLL にはない。 */
void asteria_engine_set_idle_unload(AsteriaEngine* engine, int seconds);
/* AI を載せる専用 GPU を名前で選ぶ(NULL か空なら自動。その名前の GPU がなければ自動)。次の open から効く。古い DLL にはない。 */
void asteria_engine_set_gpu(const char* name);

/* 切り替えなし入力(docs/adr/0115)。打ったキーを、日本語の所と英語の所に分ける。変換のエンジンとは別に開き、
 * どのスレッドから呼んでもよい。古い DLL にはない。 */
typedef struct AsteriaSwitchless AsteriaSwitchless;
/* 開く(読み込みが終わるまで返らない。0.2 秒ほど)。data_dir は mitsume/english.dat と KotoriEnglish.tsv の置き場。 */
AsteriaSwitchless* asteria_switchless_open(const char* dict_path, const char* data_dir);
/* 分ける。left はカーソルの前の文字、finished は打ち終わったか(0 なら打ちかけの語も考える)。ends[i] に i 番目の所の
 * 終わり(キーの数)、english[i] に英語なら 1 を入れて、所の数を返す。英語の所がないか、capacity より多ければ 0。 */
size_t asteria_switchless_split(const AsteriaSwitchless* self, const char* keys, const char* left,
                                int finished, uint32_t* ends, uint8_t* english, size_t capacity);
/* 英語の所がない keys を、もう日本語と決めてよいなら 1(英字のまま打ち始める設定。docs/adr/0120)。
 * 後から足した関数なので、呼ぶ側は無くても動くようにする。 */
int asteria_switchless_is_japanese(const AsteriaSwitchless* self, const char* keys,
                                   const char* left);
/* Space を、変換ではなく英単語の区切りとみなすなら 1。 */
int asteria_switchless_space_ends_word(const AsteriaSwitchless* self, const char* keys,
                                       const char* left);
/* かな入力で打ったときの 2 つ(docs/adr/0141)。kana は、keys を打って画面に出ているかな。打ち終わったかは渡さない。
 * 後から足した関数なので、呼ぶ側は無くても動くようにする。 */
size_t asteria_switchless_split_kana(const AsteriaSwitchless* self, const char* keys,
                                     const char* kana, const char* left, uint32_t* ends,
                                     uint8_t* english, size_t capacity);
int asteria_switchless_space_ends_word_kana(const AsteriaSwitchless* self, const char* keys,
                                            const char* kana, const char* left);
/* カーソルのある所が、コードやコマンドを書く所なら 1。left は、分からなければ NULL。 */
int asteria_switchless_is_code(const char* exe, const char* title, const char* left);
void asteria_switchless_close(AsteriaSwitchless* self);

/* 閉じる(走っている採点は打ち切る)。NULL は何もしない。 */
void asteria_engine_close(AsteriaEngine* engine);

#ifdef __cplusplus
}
#endif

#endif /* ASTERIA_ENGINE_H_ */

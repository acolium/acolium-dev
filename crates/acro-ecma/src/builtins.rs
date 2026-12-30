//! Realm creation and the staged built-in library.

use crate::bytecode::FunctionSource;
use crate::heap::{
    ATTR_ACCESSOR, ATTR_CONFIGURABLE, ATTR_DEFAULT, ATTR_ENUMERABLE, ATTR_WRITABLE, Atom, Fault,
    Heap, Kind, MAX_STRING_UNITS, NO_OBJECT, names,
};
use crate::iterator_helpers::close_with_error;
use crate::ops::{Key, PropertyDescriptor};
use crate::regexp_builtins::FlagName;
use crate::string::{JsStr, NumberText, Search, TextBuilder, lowest_bit, number_to_string};
use crate::value::{ObjRef, StrRef, Value};
use crate::vm::{ErrorKind, Exn, Failure, Realm, Rounds, Vm, VmResult};
use std::fmt::Write as _;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub(crate) enum Native {
    Noop,
    ObjectCtor,
    ObjectToString,
    ObjectValueOf,
    ObjectHasOwnProperty,
    ArrayCtor,
    ArrayPush,
    ArrayPop,
    ArrayJoin,
    ArrayIndexOf,
    FunctionCall,
    ErrorCtor,
    TypeErrorCtor,
    RangeErrorCtor,
    ReferenceErrorCtor,
    SyntaxErrorCtor,
    ErrorToString,
    ErrorStackGet,
    ErrorStackSet,
    StringCtor,
    StringCharCodeAt,
    StringIndexOf,
    StringSlice,
    NumberCtor,
    IsNaN,
    MathFloor,
    MathCeil,
    MathAbs,
    MathSqrt,
    MathMax,
    MathMin,
    MathRound,
    MathPow,
    ArrayToString,
    ArrayIsArray,
    ArrayIncludes,
    ArrayAt,
    StringIncludes,
    StringStartsWith,
    StringEndsWith,
    StringRepeat,
    NumberIsFinite,
    NumberIsNaN,
    NumberIsInteger,
    NumberIsSafeInteger,
    MathTrunc,
    MathSign,
    MathLog,
    MathExp,
    BooleanCtor,
    GlobalIsFinite,
    GlobalParseInt,
    GlobalParseFloat,
    GlobalIsNaN,
    GlobalEval,
    StringFromCharCode,
    StringFromCodePoint,
    StringRaw,
    StringCodePointAt,
    StringAt,
    FunctionApply,
    ObjectHasOwn,
    ObjectIs,
    MathAcos,
    MathAcosh,
    MathAsin,
    MathAsinh,
    MathAtan,
    MathAtanh,
    MathAtan2,
    MathCbrt,
    MathCos,
    MathCosh,
    MathExpm1,
    MathLog1p,
    MathLog2,
    MathLog10,
    MathSin,
    MathSinh,
    MathTan,
    MathTanh,
    MathHypot,
    MathFround,
    MathImul,
    MathClz32,
    ArrayConcat,
    ArraySlice,
    ArrayLastIndexOf,
    ArrayFind,
    ArrayFindIndex,
    ArrayFindLast,
    ArrayFindLastIndex,
    ArrayFill,
    ArrayOf,
    ObjectIsPrototypeOf,
    ObjectToLocaleString,
    ObjectKeys,
    ObjectGetOwnPropertyNames,
    ObjectGetOwnPropertyDescriptor,
    ObjectDefineProperty,
    ObjectPropertyIsEnumerable,
    FunctionCtor,
    FunctionBind,
    ObjectCreate,
    ObjectGetPrototypeOf,
    ObjectSetPrototypeOf,
    ObjectDefineProperties,
    ObjectGetOwnPropertyDescriptors,
    ObjectValues,
    ObjectEntries,
    ObjectAssign,
    EvalErrorCtor,
    URIErrorCtor,
    BooleanToString,
    BooleanValueOf,
    StringCharAt,
    StringConcat,
    StringLastIndexOf,
    StringSubstring,
    StringSubstr,
    StringToString,
    StringTrim,
    StringTrimStart,
    StringTrimEnd,
    StringPadStart,
    StringPadEnd,
    StringToLowerCase,
    StringToUpperCase,
    StringToLocaleLowerCase,
    StringToLocaleUpperCase,
    StringLocaleCompare,
    StringIsWellFormed,
    StringToWellFormed,
    NumberValueOf,
    NumberToString,
    NumberToFixed,
    ArrayForEach,
    ArrayMap,
    ArrayFilter,
    ArraySome,
    ArrayEvery,
    ArrayReduce,
    ArrayReduceRight,
    ArrayShift,
    ArrayUnshift,
    ArrayReverse,
    ArraySplice,
    ArraySort,
    ArrayCopyWithin,
    ArrayFlat,
    ArrayFlatMap,
    ArrayFrom,
    ArrayToSorted,
    ArrayToReversed,
    ArrayToSpliced,
    ArrayWith,
    MathRandom,
    MathF16Round,
    MathSumPrecise,
    ObjectFromEntries,
    ObjectGroupBy,
    ReflectApply,
    ReflectConstruct,
    ReflectDefineProperty,
    ReflectDeleteProperty,
    ReflectGet,
    ReflectGetOwnPropertyDescriptor,
    ReflectGetPrototypeOf,
    ReflectHas,
    ReflectOwnKeys,
    ReflectSet,
    ReflectSetPrototypeOf,
    JsonParse,
    JsonStringify,
    JsonRawJson,
    JsonIsRawJson,
    SymbolCtor,
    SymbolFor,
    SymbolKeyFor,
    SymbolToString,
    SymbolValueOf,
    SymbolDescription,
    ObjectGetOwnPropertySymbols,
    ObjectPreventExtensions,
    ObjectIsExtensible,
    ObjectFreeze,
    ObjectIsFrozen,
    ObjectSeal,
    ObjectIsSealed,
    ReflectPreventExtensions,
    ReflectIsExtensible,
    ObjectProtoGet,
    ObjectProtoSet,
    ObjectDefineGetter,
    ObjectDefineSetter,
    ObjectLookupGetter,
    ObjectLookupSetter,
    RegExpCtor,
    RegExpExec,
    RegExpTest,
    RegExpToString,
    RegExpGetSource,
    RegExpGetFlags,
    RegExpGetGlobal,
    RegExpGetIgnoreCase,
    RegExpGetMultiline,
    RegExpGetDotAll,
    RegExpGetUnicode,
    RegExpGetUnicodeSets,
    RegExpGetSticky,
    RegExpGetHasIndices,
    RegExpSymbolMatch,
    RegExpSymbolReplace,
    RegExpSymbolSearch,
    RegExpSymbolSplit,
    StringMatch,
    StringSearch,
    StringReplace,
    StringReplaceAll,
    StringSplit,
    ArrayValues,
    ArrayKeys,
    ArrayEntries,
    ArrayIteratorNext,
    IteratorSelf,
    DateCtor,
    DateNow,
    DateParse,
    DateUtc,
    DateGetTime,
    DateGetFullYear,
    DateGetUtcFullYear,
    DateGetMonth,
    DateGetUtcMonth,
    DateGetDate,
    DateGetUtcDate,
    DateGetDay,
    DateGetUtcDay,
    DateGetHours,
    DateGetUtcHours,
    DateGetMinutes,
    DateGetUtcMinutes,
    DateGetSeconds,
    DateGetUtcSeconds,
    DateGetMilliseconds,
    DateGetUtcMilliseconds,
    DateGetTimezoneOffset,
    DateGetYear,
    DateSetTime,
    DateSetFullYear,
    DateSetUtcFullYear,
    DateSetMonth,
    DateSetUtcMonth,
    DateSetDate,
    DateSetUtcDate,
    DateSetHours,
    DateSetUtcHours,
    DateSetMinutes,
    DateSetUtcMinutes,
    DateSetSeconds,
    DateSetUtcSeconds,
    DateSetMilliseconds,
    DateSetUtcMilliseconds,
    DateToString,
    DateToDateString,
    DateToTimeString,
    DateToIsoString,
    DateToUtcString,
    DateToJson,
    DateToLocaleString,
    DateToLocaleDateString,
    DateToLocaleTimeString,
    DateToPrimitive,
    GeneratorNext,
    GeneratorReturn,
    GeneratorThrow,
    PromiseCtor,
    PromiseThen,
    PromiseCatch,
    PromiseFinally,
    PromiseResolve,
    PromiseReject,
    PromiseResolveFunction,
    PromiseRejectFunction,
    PromiseFinallyThen,
    PromiseFinallyCatch,
    PromiseValueThunk,
    PromiseThrower,
    PromiseAll,
    PromiseRace,
    PromiseAllSettled,
    PromiseAllElement,
    PromiseAllSettledFulfilled,
    PromiseAllSettledRejected,
    ArrayFromAsync,
    FromAsyncFulfilled,
    FromAsyncRejected,
    StringIterator,
    StringIteratorNext,
    StringMatchAll,
    RegExpSymbolMatchAll,
    RegExpStringIteratorNext,
    RegExpEscape,
    GlobalEncodeUri,
    GlobalEncodeUriComponent,
    GlobalDecodeUri,
    GlobalDecodeUriComponent,
    ArrayToLocaleString,
    ProxyCtor,
    ProxyRevocable,
    ProxyRevoke,
    FunctionToString,
    ArrayGetSpecies,
    NumberToLocaleString,
    NumberToExponential,
    NumberToPrecision,
    GeneratorFunctionCtor,
    AsyncFunctionCtor,
    MapCtor,
    MapGet,
    MapSet,
    MapHas,
    MapDelete,
    MapClear,
    MapForEach,
    MapKeys,
    MapValues,
    MapEntries,
    MapSize,
    SetCtor,
    SetAdd,
    SetHas,
    SetDelete,
    SetClear,
    SetForEach,
    SetValues,
    SetEntries,
    SetSize,
    WeakMapCtor,
    WeakMapGet,
    WeakMapSet,
    WeakMapHas,
    WeakMapDelete,
    WeakMapGetOrInsert,
    WeakMapGetOrInsertComputed,
    WeakSetCtor,
    WeakSetAdd,
    WeakSetHas,
    WeakSetDelete,
    MapIteratorNext,
    SetIteratorNext,
    IteratorTagGet,
    IteratorTagSet,
    BigIntCtor,
    BigIntAsIntN,
    BigIntAsUintN,
    BigIntToString,
    BigIntToLocaleString,
    BigIntValueOf,
    ArrayBufferCtor,
    ArrayBufferIsView,
    ArrayBufferByteLength,
    ArrayBufferMaxByteLength,
    ArrayBufferResizable,
    ArrayBufferDetached,
    ArrayBufferSpecies,
    TypedArrayAbstractCtor,
    TypedArraySpecies,
    TypedArrayBuffer,
    TypedArrayByteLength,
    TypedArrayByteOffset,
    TypedArrayLength,
    TypedArrayToStringTag,
    Int8ArrayCtor,
    Uint8ArrayCtor,
    Uint8ArrayFromBase64,
    Uint8ArrayFromHex,
    Uint8ArrayToBase64,
    Uint8ArrayToHex,
    Uint8ArraySetFromBase64,
    Uint8ArraySetFromHex,
    Uint8ClampedArrayCtor,
    Int16ArrayCtor,
    Uint16ArrayCtor,
    Int32ArrayCtor,
    Uint32ArrayCtor,
    Float16ArrayCtor,
    Float32ArrayCtor,
    Float64ArrayCtor,
    BigInt64ArrayCtor,
    BigUint64ArrayCtor,
    TypedArrayAt,
    TypedArrayCopyWithin,
    TypedArrayEntries,
    TypedArrayEvery,
    TypedArrayFill,
    TypedArrayFilter,
    TypedArrayFind,
    TypedArrayFindIndex,
    TypedArrayFindLast,
    TypedArrayFindLastIndex,
    TypedArrayForEach,
    TypedArrayIncludes,
    TypedArrayIndexOf,
    TypedArrayJoin,
    TypedArrayKeys,
    TypedArrayLastIndexOf,
    TypedArrayMap,
    TypedArrayReduce,
    TypedArrayReduceRight,
    TypedArrayReverse,
    TypedArraySet,
    TypedArraySlice,
    TypedArraySome,
    TypedArraySort,
    TypedArraySubarray,
    TypedArrayToLocaleString,
    TypedArrayToReversed,
    TypedArrayToSorted,
    TypedArrayWith,
    TypedArrayValues,
    TypedArrayFrom,
    TypedArrayOf,
    ArrayBufferSlice,
    ArrayBufferResize,
    ArrayBufferTransfer,
    ArrayBufferTransferToFixedLength,
    AggregateErrorCtor,
    WeakRefCtor,
    ShadowRealmCtor,
    ShadowRealmEvaluate,
    ShadowRealmImportValue,
    ShadowRealmImportFulfilled,
    WeakRefDeref,
    FinalizationRegistryCtor,
    FinalizationRegistryRegister,
    FinalizationRegistryUnregister,
    SharedArrayBufferCtor,
    SharedArrayBufferByteLength,
    SharedArrayBufferGrowable,
    SharedArrayBufferMaxByteLength,
    SharedArrayBufferGrow,
    SharedArrayBufferSlice,
    DataViewCtor,
    DataViewBuffer,
    DataViewByteLength,
    DataViewByteOffset,
    DataViewGetInt8,
    DataViewGetUint8,
    DataViewGetInt16,
    DataViewGetUint16,
    DataViewGetInt32,
    DataViewGetUint32,
    DataViewGetFloat16,
    DataViewGetFloat32,
    DataViewGetFloat64,
    DataViewGetBigInt64,
    DataViewGetBigUint64,
    DataViewSetInt8,
    DataViewSetUint8,
    DataViewSetInt16,
    DataViewSetUint16,
    DataViewSetInt32,
    DataViewSetUint32,
    DataViewSetFloat16,
    DataViewSetFloat32,
    DataViewSetFloat64,
    DataViewSetBigInt64,
    DataViewSetBigUint64,
    SymbolToPrimitive,
    StringNormalize,
    AsyncGeneratorNext,
    AsyncGeneratorReturn,
    AsyncGeneratorThrow,
    AsyncGenReturnFulfilled,
    AsyncGenReturnRejected,
    AsyncGenResumeFulfilled,
    AsyncGenResumeRejected,
    AsyncFromSyncNext,
    AsyncFromSyncReturn,
    AsyncFromSyncThrow,
    AsyncFromSyncUnwrap,
    AsyncGeneratorFunctionCtor,
    IteratorCtor,
    IteratorFrom,
    IteratorCtorGet,
    IteratorCtorSet,
    IteratorMap,
    IteratorFilter,
    IteratorTake,
    IteratorDrop,
    IteratorFlatMap,
    IteratorReduce,
    IteratorToArray,
    IteratorForEach,
    IteratorSome,
    IteratorEvery,
    IteratorFind,
    IteratorHelperNext,
    IteratorHelperReturn,
    IteratorWrapNext,
    IteratorWrapReturn,
    IteratorJoin,
    IteratorIncludes,
    IteratorChunks,
    IteratorWindows,
    IteratorDispose,
    MapGroupBy,
    PromiseWithResolvers,
    PromiseTry,
    ErrorIsError,
    ErrorCaptureStackTrace,
    ErrorLimitGet,
    ErrorLimitSet,
    ErrorPrepareGet,
    ErrorPrepareSet,
    CallSiteBuiltIn,
    CallSiteIsConstructor,
    CallSiteFileName,
    CallSiteFunction,
    CallSiteFunctionName,
    CallSiteColumn,
    CallSiteLine,
    MapGetOrInsert,
    MapGetOrInsertComputed,
    SetPrototypeUnion,
    SetPrototypeIntersection,
    SetPrototypeDifference,
    SetPrototypeSymmetricDifference,
    SetPrototypeIsSubsetOf,
    SetPrototypeIsSupersetOf,
    SetPrototypeIsDisjointFrom,
    AtomicsAdd,
    AtomicsAnd,
    AtomicsCompareExchange,
    AtomicsExchange,
    AtomicsIsLockFree,
    AtomicsLoad,
    AtomicsOr,
    AtomicsStore,
    AtomicsSub,
    AtomicsWait,
    AtomicsNotify,
    AtomicsXor,
    AtomicsPause,
    AtomicsWaitAsync,
    HostEvalScript,
    HostCreateRealm,
    HostHtmlDda,
    HostFunction,
    DynamicImportDeferStep,
    AbstractModuleSourceCtor,
    AbstractModuleSourceToStringTag,
    DecoratorAddElement,
    DecoratorDecorateElements,
    DecoratorDecorateClass,
    DecoratorRunInitializers,
    DecoratorInitializeField,
    DecoratorRunFieldInitializers,
    DecoratorAccessGet,
    DecoratorAccessSet,
    DecoratorAccessHas,
    DecoratorAddInitializer,
    PromiseCapabilityExecutor,
    PromiseAny,
    PromiseAnyRejectElement,
    PromiseAllKeyed,
    PromiseAllSettledKeyed,
    PromiseKeyedResult,
    ThrowTypeError,
    FunctionHasInstance,
    IteratorConcat,
    IteratorZip,
    IteratorZipKeyed,
    DisposableStackCtor,
    DisposableStackUse,
    DisposableStackAdopt,
    DisposableStackDefer,
    DisposableStackDispose,
    DisposableStackMove,
    DisposableStackDisposed,
    SuppressedErrorCtor,
    AsyncDisposableStackCtor,
    AsyncDisposableStackUse,
    AsyncDisposableStackAdopt,
    AsyncDisposableStackDefer,
    AsyncDisposableStackDisposeAsync,
    AsyncDisposableStackMove,
    AsyncDisposableStackDisposed,
    AsyncDisposeFulfilled,
    AsyncDisposeRejected,
    ArrayBufferImmutable,
    ArrayBufferSliceToImmutable,
    ArrayBufferTransferToImmutable,
    ModuleAsyncFulfilled,
    ModuleAsyncRejected,
    DynamicImportFulfilled,
    DynamicImportRejected,
    DynamicImportLink,
    StringAnchor,
    StringBig,
    StringBlink,
    StringBold,
    StringFixed,
    StringFontcolor,
    StringFontsize,
    StringItalics,
    StringLink,
    StringSmall,
    StringStrike,
    StringSub,
    StringSup,
    GlobalEscape,
    GlobalUnescape,
    DateSetYear,
    RegExpCompile,
    AsyncIteratorDispose,
    AsyncFromSyncClose,
    RegExpLegacyInput,
    RegExpLegacyInputSet,
    RegExpLegacyLastMatch,
    RegExpLegacyLastParen,
    RegExpLegacyLeftContext,
    RegExpLegacyRightContext,
    RegExpLegacyParen1,
    RegExpLegacyParen2,
    RegExpLegacyParen3,
    RegExpLegacyParen4,
    RegExpLegacyParen5,
    RegExpLegacyParen6,
    RegExpLegacyParen7,
    RegExpLegacyParen8,
    RegExpLegacyParen9,
}

const ALL: [Native; 633] = [
    Native::Noop,
    Native::ObjectCtor,
    Native::ObjectToString,
    Native::ObjectValueOf,
    Native::ObjectHasOwnProperty,
    Native::ArrayCtor,
    Native::ArrayPush,
    Native::ArrayPop,
    Native::ArrayJoin,
    Native::ArrayIndexOf,
    Native::FunctionCall,
    Native::ErrorCtor,
    Native::TypeErrorCtor,
    Native::RangeErrorCtor,
    Native::ReferenceErrorCtor,
    Native::SyntaxErrorCtor,
    Native::ErrorToString,
    Native::ErrorStackGet,
    Native::ErrorStackSet,
    Native::StringCtor,
    Native::StringCharCodeAt,
    Native::StringIndexOf,
    Native::StringSlice,
    Native::NumberCtor,
    Native::IsNaN,
    Native::MathFloor,
    Native::MathCeil,
    Native::MathAbs,
    Native::MathSqrt,
    Native::MathMax,
    Native::MathMin,
    Native::MathRound,
    Native::MathPow,
    Native::ArrayToString,
    Native::ArrayIsArray,
    Native::ArrayIncludes,
    Native::ArrayAt,
    Native::StringIncludes,
    Native::StringStartsWith,
    Native::StringEndsWith,
    Native::StringRepeat,
    Native::NumberIsFinite,
    Native::NumberIsNaN,
    Native::NumberIsInteger,
    Native::NumberIsSafeInteger,
    Native::MathTrunc,
    Native::MathSign,
    Native::MathLog,
    Native::MathExp,
    Native::BooleanCtor,
    Native::GlobalIsFinite,
    Native::GlobalParseInt,
    Native::GlobalParseFloat,
    Native::GlobalIsNaN,
    Native::GlobalEval,
    Native::StringFromCharCode,
    Native::StringFromCodePoint,
    Native::StringRaw,
    Native::StringCodePointAt,
    Native::StringAt,
    Native::FunctionApply,
    Native::ObjectHasOwn,
    Native::ObjectIs,
    Native::MathAcos,
    Native::MathAcosh,
    Native::MathAsin,
    Native::MathAsinh,
    Native::MathAtan,
    Native::MathAtanh,
    Native::MathAtan2,
    Native::MathCbrt,
    Native::MathCos,
    Native::MathCosh,
    Native::MathExpm1,
    Native::MathLog1p,
    Native::MathLog2,
    Native::MathLog10,
    Native::MathSin,
    Native::MathSinh,
    Native::MathTan,
    Native::MathTanh,
    Native::MathHypot,
    Native::MathFround,
    Native::MathImul,
    Native::MathClz32,
    Native::ArrayConcat,
    Native::ArraySlice,
    Native::ArrayLastIndexOf,
    Native::ArrayFind,
    Native::ArrayFindIndex,
    Native::ArrayFindLast,
    Native::ArrayFindLastIndex,
    Native::ArrayFill,
    Native::ArrayOf,
    Native::ObjectIsPrototypeOf,
    Native::ObjectToLocaleString,
    Native::ObjectKeys,
    Native::ObjectGetOwnPropertyNames,
    Native::ObjectGetOwnPropertyDescriptor,
    Native::ObjectDefineProperty,
    Native::ObjectPropertyIsEnumerable,
    Native::FunctionCtor,
    Native::FunctionBind,
    Native::ObjectCreate,
    Native::ObjectGetPrototypeOf,
    Native::ObjectSetPrototypeOf,
    Native::ObjectDefineProperties,
    Native::ObjectGetOwnPropertyDescriptors,
    Native::ObjectValues,
    Native::ObjectEntries,
    Native::ObjectAssign,
    Native::EvalErrorCtor,
    Native::URIErrorCtor,
    Native::BooleanToString,
    Native::BooleanValueOf,
    Native::StringCharAt,
    Native::StringConcat,
    Native::StringLastIndexOf,
    Native::StringSubstring,
    Native::StringSubstr,
    Native::StringToString,
    Native::StringTrim,
    Native::StringTrimStart,
    Native::StringTrimEnd,
    Native::StringPadStart,
    Native::StringPadEnd,
    Native::StringToLowerCase,
    Native::StringToUpperCase,
    Native::StringToLocaleLowerCase,
    Native::StringToLocaleUpperCase,
    Native::StringLocaleCompare,
    Native::StringIsWellFormed,
    Native::StringToWellFormed,
    Native::NumberValueOf,
    Native::NumberToString,
    Native::NumberToFixed,
    Native::ArrayForEach,
    Native::ArrayMap,
    Native::ArrayFilter,
    Native::ArraySome,
    Native::ArrayEvery,
    Native::ArrayReduce,
    Native::ArrayReduceRight,
    Native::ArrayShift,
    Native::ArrayUnshift,
    Native::ArrayReverse,
    Native::ArraySplice,
    Native::ArraySort,
    Native::ArrayCopyWithin,
    Native::ArrayFlat,
    Native::ArrayFlatMap,
    Native::ArrayFrom,
    Native::ArrayToSorted,
    Native::ArrayToReversed,
    Native::ArrayToSpliced,
    Native::ArrayWith,
    Native::MathRandom,
    Native::MathF16Round,
    Native::MathSumPrecise,
    Native::ObjectFromEntries,
    Native::ObjectGroupBy,
    Native::ReflectApply,
    Native::ReflectConstruct,
    Native::ReflectDefineProperty,
    Native::ReflectDeleteProperty,
    Native::ReflectGet,
    Native::ReflectGetOwnPropertyDescriptor,
    Native::ReflectGetPrototypeOf,
    Native::ReflectHas,
    Native::ReflectOwnKeys,
    Native::ReflectSet,
    Native::ReflectSetPrototypeOf,
    Native::JsonParse,
    Native::JsonStringify,
    Native::JsonRawJson,
    Native::JsonIsRawJson,
    Native::SymbolCtor,
    Native::SymbolFor,
    Native::SymbolKeyFor,
    Native::SymbolToString,
    Native::SymbolValueOf,
    Native::SymbolDescription,
    Native::ObjectGetOwnPropertySymbols,
    Native::ObjectPreventExtensions,
    Native::ObjectIsExtensible,
    Native::ObjectFreeze,
    Native::ObjectIsFrozen,
    Native::ObjectSeal,
    Native::ObjectIsSealed,
    Native::ReflectPreventExtensions,
    Native::ReflectIsExtensible,
    Native::ObjectProtoGet,
    Native::ObjectProtoSet,
    Native::ObjectDefineGetter,
    Native::ObjectDefineSetter,
    Native::ObjectLookupGetter,
    Native::ObjectLookupSetter,
    Native::RegExpCtor,
    Native::RegExpExec,
    Native::RegExpTest,
    Native::RegExpToString,
    Native::RegExpGetSource,
    Native::RegExpGetFlags,
    Native::RegExpGetGlobal,
    Native::RegExpGetIgnoreCase,
    Native::RegExpGetMultiline,
    Native::RegExpGetDotAll,
    Native::RegExpGetUnicode,
    Native::RegExpGetUnicodeSets,
    Native::RegExpGetSticky,
    Native::RegExpGetHasIndices,
    Native::RegExpSymbolMatch,
    Native::RegExpSymbolReplace,
    Native::RegExpSymbolSearch,
    Native::RegExpSymbolSplit,
    Native::StringMatch,
    Native::StringSearch,
    Native::StringReplace,
    Native::StringReplaceAll,
    Native::StringSplit,
    Native::ArrayValues,
    Native::ArrayKeys,
    Native::ArrayEntries,
    Native::ArrayIteratorNext,
    Native::IteratorSelf,
    Native::DateCtor,
    Native::DateNow,
    Native::DateParse,
    Native::DateUtc,
    Native::DateGetTime,
    Native::DateGetFullYear,
    Native::DateGetUtcFullYear,
    Native::DateGetMonth,
    Native::DateGetUtcMonth,
    Native::DateGetDate,
    Native::DateGetUtcDate,
    Native::DateGetDay,
    Native::DateGetUtcDay,
    Native::DateGetHours,
    Native::DateGetUtcHours,
    Native::DateGetMinutes,
    Native::DateGetUtcMinutes,
    Native::DateGetSeconds,
    Native::DateGetUtcSeconds,
    Native::DateGetMilliseconds,
    Native::DateGetUtcMilliseconds,
    Native::DateGetTimezoneOffset,
    Native::DateGetYear,
    Native::DateSetTime,
    Native::DateSetFullYear,
    Native::DateSetUtcFullYear,
    Native::DateSetMonth,
    Native::DateSetUtcMonth,
    Native::DateSetDate,
    Native::DateSetUtcDate,
    Native::DateSetHours,
    Native::DateSetUtcHours,
    Native::DateSetMinutes,
    Native::DateSetUtcMinutes,
    Native::DateSetSeconds,
    Native::DateSetUtcSeconds,
    Native::DateSetMilliseconds,
    Native::DateSetUtcMilliseconds,
    Native::DateToString,
    Native::DateToDateString,
    Native::DateToTimeString,
    Native::DateToIsoString,
    Native::DateToUtcString,
    Native::DateToJson,
    Native::DateToLocaleString,
    Native::DateToLocaleDateString,
    Native::DateToLocaleTimeString,
    Native::DateToPrimitive,
    Native::GeneratorNext,
    Native::GeneratorReturn,
    Native::GeneratorThrow,
    Native::PromiseCtor,
    Native::PromiseThen,
    Native::PromiseCatch,
    Native::PromiseFinally,
    Native::PromiseResolve,
    Native::PromiseReject,
    Native::PromiseResolveFunction,
    Native::PromiseRejectFunction,
    Native::PromiseFinallyThen,
    Native::PromiseFinallyCatch,
    Native::PromiseValueThunk,
    Native::PromiseThrower,
    Native::PromiseAll,
    Native::PromiseRace,
    Native::PromiseAllSettled,
    Native::PromiseAllElement,
    Native::PromiseAllSettledFulfilled,
    Native::PromiseAllSettledRejected,
    Native::ArrayFromAsync,
    Native::FromAsyncFulfilled,
    Native::FromAsyncRejected,
    Native::StringIterator,
    Native::StringIteratorNext,
    Native::StringMatchAll,
    Native::RegExpSymbolMatchAll,
    Native::RegExpStringIteratorNext,
    Native::RegExpEscape,
    Native::GlobalEncodeUri,
    Native::GlobalEncodeUriComponent,
    Native::GlobalDecodeUri,
    Native::GlobalDecodeUriComponent,
    Native::ArrayToLocaleString,
    Native::ProxyCtor,
    Native::ProxyRevocable,
    Native::ProxyRevoke,
    Native::FunctionToString,
    Native::ArrayGetSpecies,
    Native::NumberToLocaleString,
    Native::NumberToExponential,
    Native::NumberToPrecision,
    Native::GeneratorFunctionCtor,
    Native::AsyncFunctionCtor,
    Native::MapCtor,
    Native::MapGet,
    Native::MapSet,
    Native::MapHas,
    Native::MapDelete,
    Native::MapClear,
    Native::MapForEach,
    Native::MapKeys,
    Native::MapValues,
    Native::MapEntries,
    Native::MapSize,
    Native::SetCtor,
    Native::SetAdd,
    Native::SetHas,
    Native::SetDelete,
    Native::SetClear,
    Native::SetForEach,
    Native::SetValues,
    Native::SetEntries,
    Native::SetSize,
    Native::WeakMapCtor,
    Native::WeakMapGet,
    Native::WeakMapSet,
    Native::WeakMapHas,
    Native::WeakMapDelete,
    Native::WeakMapGetOrInsert,
    Native::WeakMapGetOrInsertComputed,
    Native::WeakSetCtor,
    Native::WeakSetAdd,
    Native::WeakSetHas,
    Native::WeakSetDelete,
    Native::MapIteratorNext,
    Native::SetIteratorNext,
    Native::IteratorTagGet,
    Native::IteratorTagSet,
    Native::BigIntCtor,
    Native::BigIntAsIntN,
    Native::BigIntAsUintN,
    Native::BigIntToString,
    Native::BigIntToLocaleString,
    Native::BigIntValueOf,
    Native::ArrayBufferCtor,
    Native::ArrayBufferIsView,
    Native::ArrayBufferByteLength,
    Native::ArrayBufferMaxByteLength,
    Native::ArrayBufferResizable,
    Native::ArrayBufferDetached,
    Native::ArrayBufferSpecies,
    Native::TypedArrayAbstractCtor,
    Native::TypedArraySpecies,
    Native::TypedArrayBuffer,
    Native::TypedArrayByteLength,
    Native::TypedArrayByteOffset,
    Native::TypedArrayLength,
    Native::TypedArrayToStringTag,
    Native::Int8ArrayCtor,
    Native::Uint8ArrayCtor,
    Native::Uint8ArrayFromBase64,
    Native::Uint8ArrayFromHex,
    Native::Uint8ArrayToBase64,
    Native::Uint8ArrayToHex,
    Native::Uint8ArraySetFromBase64,
    Native::Uint8ArraySetFromHex,
    Native::Uint8ClampedArrayCtor,
    Native::Int16ArrayCtor,
    Native::Uint16ArrayCtor,
    Native::Int32ArrayCtor,
    Native::Uint32ArrayCtor,
    Native::Float16ArrayCtor,
    Native::Float32ArrayCtor,
    Native::Float64ArrayCtor,
    Native::BigInt64ArrayCtor,
    Native::BigUint64ArrayCtor,
    Native::TypedArrayAt,
    Native::TypedArrayCopyWithin,
    Native::TypedArrayEntries,
    Native::TypedArrayEvery,
    Native::TypedArrayFill,
    Native::TypedArrayFilter,
    Native::TypedArrayFind,
    Native::TypedArrayFindIndex,
    Native::TypedArrayFindLast,
    Native::TypedArrayFindLastIndex,
    Native::TypedArrayForEach,
    Native::TypedArrayIncludes,
    Native::TypedArrayIndexOf,
    Native::TypedArrayJoin,
    Native::TypedArrayKeys,
    Native::TypedArrayLastIndexOf,
    Native::TypedArrayMap,
    Native::TypedArrayReduce,
    Native::TypedArrayReduceRight,
    Native::TypedArrayReverse,
    Native::TypedArraySet,
    Native::TypedArraySlice,
    Native::TypedArraySome,
    Native::TypedArraySort,
    Native::TypedArraySubarray,
    Native::TypedArrayToLocaleString,
    Native::TypedArrayToReversed,
    Native::TypedArrayToSorted,
    Native::TypedArrayWith,
    Native::TypedArrayValues,
    Native::TypedArrayFrom,
    Native::TypedArrayOf,
    Native::ArrayBufferSlice,
    Native::ArrayBufferResize,
    Native::ArrayBufferTransfer,
    Native::ArrayBufferTransferToFixedLength,
    Native::AggregateErrorCtor,
    Native::WeakRefCtor,
    Native::ShadowRealmCtor,
    Native::ShadowRealmEvaluate,
    Native::ShadowRealmImportValue,
    Native::ShadowRealmImportFulfilled,
    Native::WeakRefDeref,
    Native::FinalizationRegistryCtor,
    Native::FinalizationRegistryRegister,
    Native::FinalizationRegistryUnregister,
    Native::SharedArrayBufferCtor,
    Native::SharedArrayBufferByteLength,
    Native::SharedArrayBufferGrowable,
    Native::SharedArrayBufferMaxByteLength,
    Native::SharedArrayBufferGrow,
    Native::SharedArrayBufferSlice,
    Native::DataViewCtor,
    Native::DataViewBuffer,
    Native::DataViewByteLength,
    Native::DataViewByteOffset,
    Native::DataViewGetInt8,
    Native::DataViewGetUint8,
    Native::DataViewGetInt16,
    Native::DataViewGetUint16,
    Native::DataViewGetInt32,
    Native::DataViewGetUint32,
    Native::DataViewGetFloat16,
    Native::DataViewGetFloat32,
    Native::DataViewGetFloat64,
    Native::DataViewGetBigInt64,
    Native::DataViewGetBigUint64,
    Native::DataViewSetInt8,
    Native::DataViewSetUint8,
    Native::DataViewSetInt16,
    Native::DataViewSetUint16,
    Native::DataViewSetInt32,
    Native::DataViewSetUint32,
    Native::DataViewSetFloat16,
    Native::DataViewSetFloat32,
    Native::DataViewSetFloat64,
    Native::DataViewSetBigInt64,
    Native::DataViewSetBigUint64,
    Native::SymbolToPrimitive,
    Native::StringNormalize,
    Native::AsyncGeneratorNext,
    Native::AsyncGeneratorReturn,
    Native::AsyncGeneratorThrow,
    Native::AsyncGenReturnFulfilled,
    Native::AsyncGenReturnRejected,
    Native::AsyncGenResumeFulfilled,
    Native::AsyncGenResumeRejected,
    Native::AsyncFromSyncNext,
    Native::AsyncFromSyncReturn,
    Native::AsyncFromSyncThrow,
    Native::AsyncFromSyncUnwrap,
    Native::AsyncGeneratorFunctionCtor,
    Native::IteratorCtor,
    Native::IteratorFrom,
    Native::IteratorCtorGet,
    Native::IteratorCtorSet,
    Native::IteratorMap,
    Native::IteratorFilter,
    Native::IteratorTake,
    Native::IteratorDrop,
    Native::IteratorFlatMap,
    Native::IteratorReduce,
    Native::IteratorToArray,
    Native::IteratorForEach,
    Native::IteratorSome,
    Native::IteratorEvery,
    Native::IteratorFind,
    Native::IteratorHelperNext,
    Native::IteratorHelperReturn,
    Native::IteratorWrapNext,
    Native::IteratorWrapReturn,
    Native::IteratorJoin,
    Native::IteratorIncludes,
    Native::IteratorChunks,
    Native::IteratorWindows,
    Native::IteratorDispose,
    Native::MapGroupBy,
    Native::PromiseWithResolvers,
    Native::PromiseTry,
    Native::ErrorIsError,
    Native::ErrorCaptureStackTrace,
    Native::ErrorLimitGet,
    Native::ErrorLimitSet,
    Native::ErrorPrepareGet,
    Native::ErrorPrepareSet,
    Native::CallSiteBuiltIn,
    Native::CallSiteIsConstructor,
    Native::CallSiteFileName,
    Native::CallSiteFunction,
    Native::CallSiteFunctionName,
    Native::CallSiteColumn,
    Native::CallSiteLine,
    Native::MapGetOrInsert,
    Native::MapGetOrInsertComputed,
    Native::SetPrototypeUnion,
    Native::SetPrototypeIntersection,
    Native::SetPrototypeDifference,
    Native::SetPrototypeSymmetricDifference,
    Native::SetPrototypeIsSubsetOf,
    Native::SetPrototypeIsSupersetOf,
    Native::SetPrototypeIsDisjointFrom,
    Native::AtomicsAdd,
    Native::AtomicsAnd,
    Native::AtomicsCompareExchange,
    Native::AtomicsExchange,
    Native::AtomicsIsLockFree,
    Native::AtomicsLoad,
    Native::AtomicsOr,
    Native::AtomicsStore,
    Native::AtomicsSub,
    Native::AtomicsWait,
    Native::AtomicsNotify,
    Native::AtomicsXor,
    Native::AtomicsPause,
    Native::AtomicsWaitAsync,
    Native::HostEvalScript,
    Native::HostCreateRealm,
    Native::HostHtmlDda,
    Native::HostFunction,
    Native::DynamicImportDeferStep,
    Native::AbstractModuleSourceCtor,
    Native::AbstractModuleSourceToStringTag,
    Native::DecoratorAddElement,
    Native::DecoratorDecorateElements,
    Native::DecoratorDecorateClass,
    Native::DecoratorRunInitializers,
    Native::DecoratorInitializeField,
    Native::DecoratorRunFieldInitializers,
    Native::DecoratorAccessGet,
    Native::DecoratorAccessSet,
    Native::DecoratorAccessHas,
    Native::DecoratorAddInitializer,
    Native::PromiseCapabilityExecutor,
    Native::PromiseAny,
    Native::PromiseAnyRejectElement,
    Native::PromiseAllKeyed,
    Native::PromiseAllSettledKeyed,
    Native::PromiseKeyedResult,
    Native::ThrowTypeError,
    Native::FunctionHasInstance,
    Native::IteratorConcat,
    Native::IteratorZip,
    Native::IteratorZipKeyed,
    Native::DisposableStackCtor,
    Native::DisposableStackUse,
    Native::DisposableStackAdopt,
    Native::DisposableStackDefer,
    Native::DisposableStackDispose,
    Native::DisposableStackMove,
    Native::DisposableStackDisposed,
    Native::SuppressedErrorCtor,
    Native::AsyncDisposableStackCtor,
    Native::AsyncDisposableStackUse,
    Native::AsyncDisposableStackAdopt,
    Native::AsyncDisposableStackDefer,
    Native::AsyncDisposableStackDisposeAsync,
    Native::AsyncDisposableStackMove,
    Native::AsyncDisposableStackDisposed,
    Native::AsyncDisposeFulfilled,
    Native::AsyncDisposeRejected,
    Native::ArrayBufferImmutable,
    Native::ArrayBufferSliceToImmutable,
    Native::ArrayBufferTransferToImmutable,
    Native::ModuleAsyncFulfilled,
    Native::ModuleAsyncRejected,
    Native::DynamicImportFulfilled,
    Native::DynamicImportRejected,
    Native::DynamicImportLink,
    Native::StringAnchor,
    Native::StringBig,
    Native::StringBlink,
    Native::StringBold,
    Native::StringFixed,
    Native::StringFontcolor,
    Native::StringFontsize,
    Native::StringItalics,
    Native::StringLink,
    Native::StringSmall,
    Native::StringStrike,
    Native::StringSub,
    Native::StringSup,
    Native::GlobalEscape,
    Native::GlobalUnescape,
    Native::DateSetYear,
    Native::RegExpCompile,
    Native::AsyncIteratorDispose,
    Native::AsyncFromSyncClose,
    Native::RegExpLegacyInput,
    Native::RegExpLegacyInputSet,
    Native::RegExpLegacyLastMatch,
    Native::RegExpLegacyLastParen,
    Native::RegExpLegacyLeftContext,
    Native::RegExpLegacyRightContext,
    Native::RegExpLegacyParen1,
    Native::RegExpLegacyParen2,
    Native::RegExpLegacyParen3,
    Native::RegExpLegacyParen4,
    Native::RegExpLegacyParen5,
    Native::RegExpLegacyParen6,
    Native::RegExpLegacyParen7,
    Native::RegExpLegacyParen8,
    Native::RegExpLegacyParen9,
];

const _: () = {
    let mut index = 0;
    while index < ALL.len() {
        assert!(ALL[index] as usize == index);
        index += 1;
    }
};

/// The `length` of a built-in function, as ECMA-262 specifies it.
pub(crate) fn native_length(native: Native) -> u8 {
    match native {
        Native::ErrorStackGet
        | Native::ErrorLimitGet
        | Native::ErrorPrepareGet
        | Native::CallSiteBuiltIn
        | Native::CallSiteIsConstructor
        | Native::CallSiteFileName
        | Native::CallSiteFunction
        | Native::CallSiteFunctionName
        | Native::CallSiteColumn
        | Native::CallSiteLine => 0,
        Native::ErrorStackSet | Native::ErrorLimitSet | Native::ErrorPrepareSet => 1,
        Native::ErrorCaptureStackTrace => 2,
        Native::DateNow
        | Native::DateGetTime
        | Native::DateGetFullYear
        | Native::DateGetUtcFullYear
        | Native::DateGetMonth
        | Native::DateGetUtcMonth
        | Native::DateGetDate
        | Native::DateGetUtcDate
        | Native::DateGetDay
        | Native::DateGetUtcDay
        | Native::DateGetHours
        | Native::DateGetUtcHours
        | Native::DateGetMinutes
        | Native::DateGetUtcMinutes
        | Native::DateGetSeconds
        | Native::DateGetUtcSeconds
        | Native::DateGetMilliseconds
        | Native::DateGetUtcMilliseconds
        | Native::DateGetTimezoneOffset
        | Native::DateGetYear
        | Native::DateToString
        | Native::DateToDateString
        | Native::DateToTimeString
        | Native::DateToIsoString
        | Native::DateToUtcString
        | Native::DateToLocaleString
        | Native::DateToLocaleDateString
        | Native::DateToLocaleTimeString
        | Native::FunctionToString
        | Native::ArrayGetSpecies
        | Native::NumberToLocaleString => 0,
        Native::DateParse
        | Native::DateSetTime
        | Native::DateSetDate
        | Native::DateSetUtcDate
        | Native::DateSetMilliseconds
        | Native::DateSetUtcMilliseconds
        | Native::DateToJson
        | Native::DateToPrimitive => 1,
        Native::DateSetMonth
        | Native::DateSetUtcMonth
        | Native::DateSetSeconds
        | Native::DateSetUtcSeconds => 2,
        Native::DateSetFullYear
        | Native::DateSetUtcFullYear
        | Native::DateSetMinutes
        | Native::DateSetUtcMinutes => 3,
        Native::DateSetHours | Native::DateSetUtcHours => 4,
        Native::NumberToExponential | Native::NumberToPrecision => 1,
        Native::MapCtor
        | Native::SetCtor
        | Native::WeakMapCtor
        | Native::WeakSetCtor
        | Native::MapClear
        | Native::MapKeys
        | Native::MapValues
        | Native::MapEntries
        | Native::MapSize
        | Native::SetClear
        | Native::SetValues
        | Native::SetEntries
        | Native::SetSize
        | Native::MapIteratorNext
        | Native::SetIteratorNext
        | Native::IteratorTagGet
        | Native::BigIntToString
        | Native::BigIntToLocaleString
        | Native::BigIntValueOf
        | Native::ArrayBufferByteLength
        | Native::ArrayBufferMaxByteLength
        | Native::ArrayBufferResizable
        | Native::ArrayBufferDetached
        | Native::ArrayBufferImmutable
        | Native::ArrayBufferSpecies
        | Native::TypedArrayAbstractCtor
        | Native::AbstractModuleSourceCtor
        | Native::AbstractModuleSourceToStringTag
        | Native::DecoratorAddElement
        | Native::DecoratorDecorateElements
        | Native::DecoratorDecorateClass
        | Native::DecoratorRunInitializers
        | Native::DecoratorInitializeField
        | Native::DecoratorRunFieldInitializers
        | Native::TypedArraySpecies
        | Native::TypedArrayBuffer
        | Native::TypedArrayByteLength
        | Native::TypedArrayByteOffset
        | Native::TypedArrayLength
        | Native::TypedArrayToStringTag => 0,
        Native::ArrayBufferCtor => 1,
        Native::TypedArrayEntries
        | Native::TypedArrayKeys
        | Native::Uint8ArrayToBase64
        | Native::Uint8ArrayToHex
        | Native::TypedArrayReverse
        | Native::TypedArrayToLocaleString
        | Native::TypedArrayToReversed
        | Native::TypedArrayValues
        | Native::TypedArrayOf
        | Native::ArrayBufferTransfer
        | Native::ArrayBufferTransferToFixedLength
        | Native::ArrayBufferTransferToImmutable
        | Native::ModuleAsyncFulfilled
        | Native::ModuleAsyncRejected
        | Native::DynamicImportFulfilled
        | Native::DynamicImportRejected
        | Native::DynamicImportDeferStep
        | Native::DynamicImportLink => 0,
        Native::StringBig
        | Native::StringBlink
        | Native::StringBold
        | Native::StringFixed
        | Native::StringItalics
        | Native::StringSmall
        | Native::StringStrike
        | Native::StringSub
        | Native::StringSup => 0,
        Native::StringAnchor
        | Native::StringFontcolor
        | Native::StringFontsize
        | Native::StringLink => 1,
        Native::RegExpCompile => 2,
        Native::RegExpLegacyInputSet => 1,
        Native::RegExpLegacyInput
        | Native::RegExpLegacyLastMatch
        | Native::RegExpLegacyLastParen
        | Native::RegExpLegacyLeftContext
        | Native::RegExpLegacyRightContext
        | Native::RegExpLegacyParen1
        | Native::RegExpLegacyParen2
        | Native::RegExpLegacyParen3
        | Native::RegExpLegacyParen4
        | Native::RegExpLegacyParen5
        | Native::RegExpLegacyParen6
        | Native::RegExpLegacyParen7
        | Native::RegExpLegacyParen8
        | Native::RegExpLegacyParen9 => 0,
        Native::TypedArrayAt
        | Native::Uint8ArrayFromBase64
        | Native::Uint8ArrayFromHex
        | Native::Uint8ArraySetFromBase64
        | Native::Uint8ArraySetFromHex
        | Native::TypedArrayEvery
        | Native::TypedArrayFill
        | Native::TypedArrayFilter
        | Native::TypedArrayFind
        | Native::TypedArrayFindIndex
        | Native::TypedArrayFindLast
        | Native::TypedArrayFindLastIndex
        | Native::TypedArrayForEach
        | Native::TypedArrayIncludes
        | Native::TypedArrayIndexOf
        | Native::TypedArrayJoin
        | Native::TypedArrayLastIndexOf
        | Native::TypedArrayMap
        | Native::TypedArrayReduce
        | Native::TypedArrayReduceRight
        | Native::TypedArraySet
        | Native::TypedArraySome
        | Native::TypedArraySort
        | Native::TypedArrayToSorted
        | Native::TypedArrayFrom
        | Native::ArrayBufferResize => 1,
        Native::TypedArrayCopyWithin
        | Native::TypedArraySlice
        | Native::TypedArraySubarray
        | Native::TypedArrayWith
        | Native::ArrayBufferSlice
        | Native::ArrayBufferSliceToImmutable => 2,
        Native::ArrayBufferIsView => 1,
        Native::Int8ArrayCtor => 3,
        Native::Uint8ArrayCtor => 3,
        Native::Uint8ClampedArrayCtor => 3,
        Native::Int16ArrayCtor => 3,
        Native::Uint16ArrayCtor => 3,
        Native::Int32ArrayCtor => 3,
        Native::Uint32ArrayCtor => 3,
        Native::Float16ArrayCtor => 3,
        Native::Float32ArrayCtor => 3,
        Native::Float64ArrayCtor => 3,
        Native::BigInt64ArrayCtor => 3,
        Native::BigUint64ArrayCtor => 3,

        Native::IteratorTagSet | Native::BigIntCtor => 1,
        Native::BigIntAsIntN | Native::BigIntAsUintN => 2,
        Native::MapGet
        | Native::MapHas
        | Native::MapDelete
        | Native::MapForEach
        | Native::SetHas
        | Native::SetDelete
        | Native::SetForEach
        | Native::WeakMapGet
        | Native::WeakMapHas
        | Native::WeakMapDelete
        | Native::WeakSetHas
        | Native::WeakSetDelete
        | Native::SetAdd
        | Native::WeakSetAdd => 1,
        Native::WeakRefDeref
        | Native::StringNormalize
        | Native::SharedArrayBufferByteLength
        | Native::SharedArrayBufferGrowable
        | Native::SharedArrayBufferMaxByteLength
        | Native::DataViewBuffer
        | Native::DataViewByteLength
        | Native::DataViewByteOffset => 0,
        Native::SharedArrayBufferCtor | Native::SharedArrayBufferGrow | Native::DataViewCtor => 1,
        Native::SharedArrayBufferSlice => 2,
        Native::DataViewGetInt8
        | Native::DataViewGetUint8
        | Native::DataViewGetInt16
        | Native::DataViewGetUint16
        | Native::DataViewGetInt32
        | Native::DataViewGetUint32
        | Native::DataViewGetFloat16
        | Native::DataViewGetFloat32
        | Native::DataViewGetFloat64
        | Native::DataViewGetBigInt64
        | Native::DataViewGetBigUint64 => 1,
        Native::DataViewSetInt8
        | Native::DataViewSetUint8
        | Native::DataViewSetInt16
        | Native::DataViewSetUint16
        | Native::DataViewSetInt32
        | Native::DataViewSetUint32
        | Native::DataViewSetFloat16
        | Native::DataViewSetFloat32
        | Native::DataViewSetFloat64
        | Native::DataViewSetBigInt64
        | Native::DataViewSetBigUint64 => 2,
        Native::AggregateErrorCtor | Native::FinalizationRegistryRegister => 2,
        Native::WeakRefCtor
        | Native::FinalizationRegistryCtor
        | Native::FinalizationRegistryUnregister
        | Native::ShadowRealmEvaluate
        | Native::ShadowRealmImportFulfilled
        | Native::SymbolToPrimitive => 1,
        Native::ShadowRealmCtor => 0,
        Native::ShadowRealmImportValue => 2,
        Native::MapSet | Native::WeakMapSet => 2,
        Native::DateCtor | Native::DateUtc => 7,
        Native::Noop
        | Native::ObjectToString
        | Native::ObjectValueOf
        | Native::ErrorToString
        | Native::ArrayToString
        | Native::ArrayPop
        | Native::ArrayShift
        | Native::ArrayReverse
        | Native::ArrayFlat
        | Native::ArrayToReversed
        | Native::ArrayOf
        | Native::ObjectToLocaleString
        | Native::BooleanToString
        | Native::BooleanValueOf
        | Native::StringToString
        | Native::StringTrim
        | Native::StringTrimStart
        | Native::StringTrimEnd
        | Native::StringToLowerCase
        | Native::StringToUpperCase
        | Native::StringToLocaleLowerCase
        | Native::StringToLocaleUpperCase
        | Native::StringIsWellFormed
        | Native::StringToWellFormed
        | Native::NumberValueOf
        | Native::MathRandom
        | Native::ObjectProtoGet
        | Native::SymbolCtor
        | Native::SymbolToString
        | Native::SymbolValueOf
        | Native::SymbolDescription
        | Native::RegExpToString
        | Native::RegExpGetSource
        | Native::RegExpGetFlags
        | Native::RegExpGetGlobal
        | Native::RegExpGetIgnoreCase
        | Native::RegExpGetMultiline
        | Native::RegExpGetDotAll
        | Native::RegExpGetUnicode
        | Native::RegExpGetUnicodeSets
        | Native::RegExpGetSticky
        | Native::RegExpGetHasIndices
        | Native::ArrayIteratorNext
        | Native::ArrayValues
        | Native::ArrayKeys
        | Native::ArrayEntries
        | Native::IteratorSelf
        | Native::StringIterator
        | Native::RegExpStringIteratorNext
        | Native::ArrayToLocaleString
        | Native::StringIteratorNext
        | Native::ProxyRevoke => 0,
        Native::StringSlice
        | Native::ObjectHasOwn
        | Native::ObjectIs
        | Native::ObjectGroupBy
        | Native::MathMax
        | Native::MathMin
        | Native::MathPow
        | Native::FunctionApply
        | Native::MathAtan2
        | Native::MathHypot
        | Native::MathImul
        | Native::ArraySlice
        | Native::ObjectGetOwnPropertyDescriptor
        | Native::ObjectCreate
        | Native::ObjectSetPrototypeOf
        | Native::ObjectDefineProperties
        | Native::ObjectAssign
        | Native::StringSubstring
        | Native::StringSubstr
        | Native::ArraySplice
        | Native::ArrayCopyWithin
        | Native::ArrayToSpliced
        | Native::ArrayWith
        | Native::ReflectConstruct
        | Native::ReflectDeleteProperty
        | Native::ReflectGet
        | Native::ReflectGetOwnPropertyDescriptor
        | Native::ReflectHas
        | Native::ReflectSetPrototypeOf
        | Native::JsonParse
        | Native::ObjectDefineGetter
        | Native::ObjectDefineSetter
        | Native::RegExpCtor
        | Native::RegExpSymbolReplace
        | Native::RegExpSymbolSplit
        | Native::StringReplace
        | Native::StringReplaceAll
        | Native::GlobalParseInt
        | Native::PromiseThen
        | Native::StringSplit
        | Native::ProxyCtor
        | Native::ProxyRevocable => 2,
        Native::ObjectDefineProperty
        | Native::ReflectApply
        | Native::ReflectDefineProperty
        | Native::ReflectSet
        | Native::JsonStringify => 3,
        Native::JsonRawJson | Native::JsonIsRawJson => 1,
        Native::ObjectCtor
        | Native::ObjectHasOwnProperty
        | Native::ArrayCtor
        | Native::ArrayPush
        | Native::ArrayJoin
        | Native::ArrayIndexOf
        | Native::FunctionCall
        | Native::ErrorCtor
        | Native::TypeErrorCtor
        | Native::RangeErrorCtor
        | Native::ReferenceErrorCtor
        | Native::SyntaxErrorCtor
        | Native::EvalErrorCtor
        | Native::URIErrorCtor
        | Native::StringCtor
        | Native::StringCharCodeAt
        | Native::StringIndexOf
        | Native::NumberCtor
        | Native::IsNaN
        | Native::MathFloor
        | Native::MathCeil
        | Native::MathAbs
        | Native::MathSqrt
        | Native::MathRound
        | Native::ArrayIsArray
        | Native::ArrayIncludes
        | Native::ArrayAt
        | Native::StringIncludes
        | Native::StringStartsWith
        | Native::StringEndsWith
        | Native::StringRepeat
        | Native::NumberIsFinite
        | Native::NumberIsNaN
        | Native::NumberIsInteger
        | Native::NumberIsSafeInteger
        | Native::MathTrunc
        | Native::MathSign
        | Native::MathLog
        | Native::MathExp
        | Native::BooleanCtor
        | Native::GlobalIsFinite
        | Native::GlobalParseFloat
        | Native::GlobalIsNaN
        | Native::GlobalEval
        | Native::StringFromCharCode
        | Native::StringFromCodePoint
        | Native::StringRaw
        | Native::StringCodePointAt
        | Native::StringAt
        | Native::MathAcos
        | Native::MathAcosh
        | Native::MathAsin
        | Native::MathAsinh
        | Native::MathAtan
        | Native::MathAtanh
        | Native::MathCbrt
        | Native::MathCos
        | Native::MathCosh
        | Native::MathExpm1
        | Native::MathLog1p
        | Native::MathLog2
        | Native::MathLog10
        | Native::MathSin
        | Native::MathSinh
        | Native::MathTan
        | Native::MathTanh
        | Native::MathFround
        | Native::MathClz32
        | Native::ArrayConcat
        | Native::ArrayLastIndexOf
        | Native::ArrayFind
        | Native::ArrayFindIndex
        | Native::ArrayFindLast
        | Native::ArrayFindLastIndex
        | Native::ArrayFill
        | Native::ObjectIsPrototypeOf
        | Native::ObjectKeys
        | Native::ObjectGetOwnPropertyNames
        | Native::ObjectPropertyIsEnumerable
        | Native::FunctionCtor
        | Native::GeneratorFunctionCtor
        | Native::AsyncFunctionCtor
        | Native::AsyncGeneratorFunctionCtor
        | Native::FunctionBind
        | Native::ObjectGetPrototypeOf
        | Native::ObjectGetOwnPropertyDescriptors
        | Native::ObjectValues
        | Native::ObjectEntries
        | Native::StringCharAt
        | Native::StringConcat
        | Native::StringLastIndexOf
        | Native::StringPadStart
        | Native::StringPadEnd
        | Native::StringLocaleCompare
        | Native::NumberToString
        | Native::NumberToFixed
        | Native::ArrayForEach
        | Native::ArrayMap
        | Native::ArrayFilter
        | Native::ArraySome
        | Native::ArrayEvery
        | Native::ArrayReduce
        | Native::ArrayReduceRight
        | Native::ArrayUnshift
        | Native::ArraySort
        | Native::ArrayFlatMap
        | Native::ArrayFrom
        | Native::ArrayToSorted
        | Native::MathF16Round
        | Native::MathSumPrecise
        | Native::ObjectFromEntries
        | Native::ReflectGetPrototypeOf
        | Native::ReflectOwnKeys
        | Native::SymbolFor
        | Native::SymbolKeyFor
        | Native::ObjectGetOwnPropertySymbols
        | Native::ObjectPreventExtensions
        | Native::ObjectIsExtensible
        | Native::ObjectFreeze
        | Native::ObjectIsFrozen
        | Native::ObjectSeal
        | Native::ObjectIsSealed
        | Native::ReflectPreventExtensions
        | Native::ReflectIsExtensible
        | Native::ObjectProtoSet
        | Native::ObjectLookupGetter
        | Native::ObjectLookupSetter
        | Native::RegExpExec
        | Native::RegExpTest
        | Native::RegExpEscape
        | Native::RegExpSymbolMatch
        | Native::RegExpSymbolSearch
        | Native::StringMatch
        | Native::GeneratorNext
        | Native::GeneratorReturn
        | Native::GeneratorThrow
        | Native::PromiseCtor
        | Native::PromiseCatch
        | Native::PromiseFinally
        | Native::PromiseResolve
        | Native::PromiseReject
        | Native::PromiseResolveFunction
        | Native::PromiseRejectFunction
        | Native::PromiseFinallyThen
        | Native::PromiseFinallyCatch
        | Native::AsyncGeneratorNext
        | Native::AsyncGeneratorReturn
        | Native::AsyncGeneratorThrow
        | Native::AsyncGenReturnFulfilled
        | Native::AsyncGenReturnRejected
        | Native::AsyncGenResumeFulfilled
        | Native::AsyncGenResumeRejected
        | Native::AsyncFromSyncNext
        | Native::AsyncFromSyncReturn
        | Native::AsyncFromSyncThrow
        | Native::AsyncFromSyncUnwrap
        | Native::AsyncFromSyncClose
        | Native::PromiseAll
        | Native::PromiseAny
        | Native::PromiseRace
        | Native::PromiseAllSettled
        | Native::PromiseAllElement
        | Native::PromiseAllSettledFulfilled
        | Native::PromiseAllSettledRejected
        | Native::ArrayFromAsync
        | Native::FromAsyncFulfilled
        | Native::FromAsyncRejected
        | Native::StringMatchAll
        | Native::RegExpSymbolMatchAll
        | Native::GlobalEncodeUri
        | Native::GlobalEncodeUriComponent
        | Native::GlobalDecodeUri
        | Native::GlobalDecodeUriComponent
        | Native::GlobalEscape
        | Native::GlobalUnescape
        | Native::DateSetYear
        | Native::StringSearch => 1,
        Native::IteratorFrom
        | Native::IteratorCtorGet
        | Native::IteratorCtorSet
        | Native::IteratorMap
        | Native::IteratorFilter
        | Native::IteratorTake
        | Native::IteratorDrop
        | Native::IteratorFlatMap
        | Native::IteratorReduce
        | Native::IteratorForEach
        | Native::IteratorSome
        | Native::IteratorEvery
        | Native::IteratorFind
        | Native::IteratorHelperNext
        | Native::IteratorHelperReturn
        | Native::IteratorWrapNext
        | Native::IteratorWrapReturn
        | Native::PromiseTry
        | Native::ErrorIsError
        | Native::SetPrototypeUnion
        | Native::SetPrototypeIntersection
        | Native::SetPrototypeDifference
        | Native::SetPrototypeSymmetricDifference
        | Native::SetPrototypeIsSubsetOf
        | Native::SetPrototypeIsSupersetOf
        | Native::SetPrototypeIsDisjointFrom => 1,
        Native::MapGroupBy
        | Native::MapGetOrInsert
        | Native::MapGetOrInsertComputed
        | Native::WeakMapGetOrInsert
        | Native::WeakMapGetOrInsertComputed => 2,
        Native::PromiseWithResolvers => 0,
        Native::IteratorJoin
        | Native::IteratorIncludes
        | Native::IteratorChunks
        | Native::IteratorWindows => 1,
        Native::IteratorDispose | Native::AsyncIteratorDispose => 0,
        Native::AtomicsAdd
        | Native::AtomicsAnd
        | Native::AtomicsExchange
        | Native::AtomicsOr
        | Native::AtomicsStore
        | Native::AtomicsSub
        | Native::AtomicsNotify
        | Native::AtomicsXor => 3,
        Native::AtomicsCompareExchange | Native::AtomicsWait | Native::AtomicsWaitAsync => 4,
        Native::AtomicsIsLockFree | Native::HostEvalScript => 1,
        Native::DecoratorAccessGet
        | Native::DecoratorAccessHas
        | Native::DecoratorAddInitializer => 1,
        Native::DecoratorAccessSet => 2,
        Native::AtomicsLoad => 2,
        Native::AtomicsPause
        | Native::PromiseValueThunk
        | Native::PromiseThrower
        | Native::HostCreateRealm
        | Native::HostHtmlDda
        | Native::HostFunction
        | Native::ThrowTypeError => 0,
        Native::PromiseCapabilityExecutor => 2,
        Native::FunctionHasInstance => 1,
        Native::IteratorConcat | Native::IteratorCtor | Native::IteratorToArray => 0,
        Native::IteratorZip | Native::IteratorZipKeyed => 1,
        Native::DisposableStackCtor
        | Native::DisposableStackDispose
        | Native::DisposableStackMove
        | Native::DisposableStackDisposed => 0,
        Native::DisposableStackUse | Native::DisposableStackDefer => 1,
        Native::DisposableStackAdopt => 2,
        Native::SuppressedErrorCtor => 3,
        Native::AsyncDisposableStackCtor
        | Native::AsyncDisposableStackDisposeAsync
        | Native::AsyncDisposableStackMove
        | Native::AsyncDisposableStackDisposed => 0,
        Native::AsyncDisposableStackUse | Native::AsyncDisposableStackDefer => 1,
        Native::AsyncDisposableStackAdopt => 2,
        Native::AsyncDisposeFulfilled => 1,
        Native::AsyncDisposeRejected => 2,
        Native::PromiseAnyRejectElement => 1,
        Native::PromiseAllKeyed | Native::PromiseAllSettledKeyed | Native::PromiseKeyedResult => 1,
    }
}

// Realm bootstrap defines hundreds of methods on independently allocated objects,
// but repeatedly uses a small vocabulary of immutable ASCII property names.
// The direct-mapped cache has no allocations and is discarded with the builder;
// entries are verified against the realm's actual atom strings on every hit.
const BOOTSTRAP_ATOM_CACHE_SLOTS: usize = 64;

struct Builder<'h> {
    heap: &'h mut Heap,
    function_proto: ObjRef,
    /// The realm the built-in functions belong to.
    realm: u16,
    /// Every standard built-in function starts with the same descriptor
    /// layout; bootstrap the shape once and reuse it for subsequent natives.
    native_shape: Option<u32>,
    /// Immutable primitive strings can be shared across built-in function
    /// `name` properties. A fixed small cache avoids a per-realm hash table.
    frequent_names: [Value; 16],
    /// Lookup hints only: neither string identity nor atom IDs cross realms.
    property_atoms: [u32; BOOTSTRAP_ATOM_CACHE_SLOTS],
}

impl<'h> Builder<'h> {
    /// A builder of more built-ins for the current realm.
    fn of_current_realm(vm: &'h mut Vm) -> Self {
        Self {
            heap: &mut vm.heap,
            function_proto: vm.realm.function_proto,
            realm: vm.realm_id,
            native_shape: None,
            frequent_names: [Value::UNDEFINED; 16],
            property_atoms: [u32::MAX; BOOTSTRAP_ATOM_CACHE_SLOTS],
        }
    }

    fn intern_property_name(&mut self, name: &str) -> Result<Atom, Fault> {
        if !name.is_ascii() || name.is_empty() {
            return self.heap.intern_str(name);
        }
        let bytes = name.as_bytes();
        // A cheap index for known bootstrap names; a collision is always
        // resolved by comparing the complete stored name before reuse.
        let slot = (bytes.len().wrapping_mul(131)
            ^ usize::from(bytes[0]).wrapping_mul(17)
            ^ usize::from(bytes[bytes.len() - 1]))
            & (BOOTSTRAP_ATOM_CACHE_SLOTS - 1);
        let candidate = self.property_atoms[slot];
        if candidate != u32::MAX
            && self
                .heap
                .atoms
                .name(Atom(candidate))
                .is_some_and(|text| match text {
                    JsStr::Latin1(stored) => **stored == *bytes,
                    JsStr::Utf16(_) => false,
                })
        {
            return Ok(Atom(candidate));
        }
        let atom = self.heap.intern_str(name)?;
        // A failed intern never enters the cache. No collection runs
        // while the builder exists, and atoms are never renumbered.
        self.property_atoms[slot] = atom.0;
        Ok(atom)
    }

    fn object(&mut self, proto: ObjRef) -> Result<ObjRef, Fault> {
        self.heap.alloc_object(Value::object(proto), Kind::Ordinary)
    }

    fn native(&mut self, id: Native) -> Result<ObjRef, Fault> {
        self.heap.alloc_object(
            Value::object(self.function_proto),
            Kind::Native(id as u16, self.realm),
        )
    }

    /// A built-in data property: writable and configurable, but not enumerable.
    fn define(&mut self, target: ObjRef, name: &str, value: Value) -> Result<(), Fault> {
        self.define_with(target, name, value, ATTR_WRITABLE | ATTR_CONFIGURABLE)
    }

    /// A built-in constant, which is neither writable, enumerable nor configurable.
    fn constant(&mut self, target: ObjRef, name: &str, value: Value) -> Result<(), Fault> {
        self.define_with(target, name, value, 0)
    }

    fn define_with(
        &mut self,
        target: ObjRef,
        name: &str,
        value: Value,
        attrs: u8,
    ) -> Result<(), Fault> {
        let atom = self.intern_property_name(name)?;
        self.heap.add_property_with(target, atom, value, attrs)?;
        Ok(())
    }

    /// Defines a built-in accessor with only a getter, named `get name`.
    fn getter(&mut self, target: ObjRef, name: &str, id: Native) -> Result<(), Fault> {
        self.accessor(target, name, id, None)
    }

    /// Defines a built-in accessor with a getter and, when given, a setter.
    fn accessor(
        &mut self,
        target: ObjRef,
        name: &str,
        get: Native,
        set: Option<Native>,
    ) -> Result<(), Fault> {
        let key = self.intern_property_name(name)?;
        self.accessor_under(target, key, name, get, set)
    }

    /// Defines a built-in accessor under the key `key`. Its functions are named after `name`,
    /// which is how a symbol key is written, such as `[Symbol.species]`.
    fn accessor_under(
        &mut self,
        target: ObjRef,
        key: Atom,
        name: &str,
        get: Native,
        set: Option<Native>,
    ) -> Result<(), Fault> {
        if self.realm == 0 && set.is_none() {
            return self.heap.add_lazy_method(
                target,
                key,
                Value::lazy_native(get as u16, true),
                ATTR_ACCESSOR | ATTR_CONFIGURABLE,
            );
        }
        let function = self.native(get)?;
        self.function_properties(function, &format!("get {name}"), native_length(get))?;
        let setter = match set {
            Some(id) => {
                let function = self.native(id)?;
                self.function_properties(function, &format!("set {name}"), native_length(id))?;
                function.0
            }
            None => NO_OBJECT,
        };
        let kind = Kind::Accessor {
            get: function.0,
            set: setter,
        };
        let pair = self.heap.alloc_object(Value::NULL, kind)?;
        self.heap.add_property_with(
            target,
            key,
            Value::object(pair),
            ATTR_ACCESSOR | ATTR_CONFIGURABLE,
        )?;
        Ok(())
    }

    /// Defines a built-in method under a symbol key. Its function name is `name`, such as
    /// `[Symbol.match]`.
    fn symbol_method(
        &mut self,
        target: ObjRef,
        symbol: Atom,
        name: &str,
        id: Native,
    ) -> Result<(), Fault> {
        self.symbol_method_with(target, symbol, name, id, ATTR_WRITABLE | ATTR_CONFIGURABLE)
    }

    /// A symbol-keyed method with the given attributes. The `@@toPrimitive` methods of
    /// Date.prototype and Symbol.prototype are the read-only ones.
    fn symbol_method_with(
        &mut self,
        target: ObjRef,
        symbol: Atom,
        name: &str,
        id: Native,
        attributes: u8,
    ) -> Result<(), Fault> {
        if self.realm == 0 {
            return self.heap.add_lazy_method(
                target,
                symbol,
                Value::lazy_native(id as u16, false),
                attributes,
            );
        }
        let function = self.native(id)?;
        self.function_properties(function, name, native_length(id))?;
        self.heap
            .add_property_with(target, symbol, Value::object(function), attributes)?;
        Ok(())
    }

    /// A Temporal built-in function named `name`, which the caller defines.
    #[cfg(feature = "temporal")]
    fn temporal_function(&mut self, op: crate::temporal::Op, name: &str) -> Result<ObjRef, Fault> {
        self.function_with_id(crate::temporal::id(op), name, crate::temporal::length(op))
    }

    /// An Intl built-in function named `name`, which the caller defines.
    #[cfg(feature = "intl")]
    fn intl_function(&mut self, op: crate::intl::Op, name: &str) -> Result<ObjRef, Fault> {
        self.function_with_id(crate::intl::id(op), name, crate::intl::length(op))
    }

    fn function_with_id(&mut self, id: u16, name: &str, length: u8) -> Result<ObjRef, Fault> {
        let function = self.heap.alloc_object(
            Value::object(self.function_proto),
            Kind::Native(id, self.realm),
        )?;
        self.function_properties(function, name, length)?;
        Ok(function)
    }

    /// Defines an accessor whose getter is the function `getter`.
    fn define_getter(&mut self, target: ObjRef, name: &str, getter: ObjRef) -> Result<(), Fault> {
        let key = self.intern_property_name(name)?;
        let kind = Kind::Accessor {
            get: getter.0,
            set: NO_OBJECT,
        };
        let pair = self.heap.alloc_object(Value::NULL, kind)?;
        self.heap.add_property_with(
            target,
            key,
            Value::object(pair),
            ATTR_ACCESSOR | ATTR_CONFIGURABLE,
        )?;
        Ok(())
    }

    /// Defines a built-in method that is made when it is first read. Methods of other realms than
    /// the first are made at once, because a realm lives as long as one of its functions.
    fn method(&mut self, target: ObjRef, name: &str, id: Native) -> Result<(), Fault> {
        if self.realm != 0 {
            return self.function(target, name, id).map(|_| ());
        }
        let key = self.intern_property_name(name)?;
        self.heap.add_lazy_method(
            target,
            key,
            Value::lazy_native(id as u16, false),
            ATTR_WRITABLE | ATTR_CONFIGURABLE,
        )
    }

    /// Defines a built-in method and returns its function.
    fn function(&mut self, target: ObjRef, name: &str, id: Native) -> Result<ObjRef, Fault> {
        let function = self.native(id)?;
        self.define(target, name, Value::object(function))?;
        self.function_properties(function, name, native_length(id))?;
        Ok(function)
    }

    /// The `length` and `name` own properties of a built-in function: read-only and not
    /// enumerable, but configurable. They are defined in that order.
    fn function_properties(
        &mut self,
        function: ObjRef,
        name: &str,
        length: u8,
    ) -> Result<(), Fault> {
        let name = self.string(name)?;
        let length = Value::number(f64::from(length));
        if let Some(shape) = self.native_shape {
            return self
                .heap
                .initialize_builtin_function(function, shape, length, name);
        }
        // Every native function uses the reserved atoms. Re-interning the
        // literal names hundreds of times during each realm bootstrap builds
        // temporary UTF-16 strings and performs redundant hash lookups.
        self.heap
            .add_property_with(function, names::LENGTH, length, ATTR_CONFIGURABLE)?;
        self.heap
            .add_property_with(function, names::NAME, name, ATTR_CONFIGURABLE)?;
        self.native_shape = Some(self.heap.object(function)?.shape);
        Ok(())
    }

    fn string(&mut self, text: &str) -> Result<Value, Fault> {
        let cached = match text {
            "toString" => Some(0),
            "next" => Some(1),
            "valueOf" => Some(2),
            "toLocaleString" => Some(3),
            "forEach" => Some(4),
            "return" => Some(5),
            "values" => Some(6),
            "entries" => Some(7),
            "slice" => Some(8),
            "includes" => Some(9),
            "keys" => Some(10),
            "has" => Some(11),
            "delete" => Some(12),
            "set" => Some(13),
            // The standard species accessors share this immutable getter name.
            // Reuse it instead of a three-use short name without growing the cache.
            "get [Symbol.species]" => Some(14),
            "concat" => Some(15),
            _ => None,
        };
        if let Some(index) = cached {
            let value = self.frequent_names[index];
            if !value.is_undefined() {
                return Ok(value);
            }
        }
        let value = Value::string(self.heap.alloc_string(JsStr::from_str_lossless(text))?);
        if let Some(index) = cached {
            self.frequent_names[index] = value;
        }
        Ok(value)
    }

    fn constructor(
        &mut self,
        global: ObjRef,
        name: &str,
        id: Native,
        proto: ObjRef,
    ) -> Result<ObjRef, Fault> {
        let constructor = self.function(global, name, id)?;
        self.heap
            .add_property_with(constructor, names::PROTOTYPE, Value::object(proto), 0)?;
        self.heap.add_property_with(
            proto,
            names::CONSTRUCTOR,
            Value::object(constructor),
            ATTR_WRITABLE | ATTR_CONFIGURABLE,
        )?;
        Ok(constructor)
    }
}

/// The function, or the accessor with it, of a built-in method of the first realm that is read for
/// the first time. It is named after its property, as functions with other names are made at once.
#[cold]
#[inline(never)]
pub(crate) fn make_lazy_native(vm: &mut Vm, lazy: Value, key: Atom) -> VmResult<Value> {
    let native = lazy
        .as_lazy_native()
        .and_then(|(id, getter)| Some((*ALL.get(usize::from(id))?, getter)));
    let (native, getter) = native.ok_or(Exn(&Failure::Internal("bad built-in method")))?;
    let mut name = vm.heap.atoms.name(key).map(JsStr::to_rust_string);
    if vm.heap.atoms.is_symbol(key) {
        name = name.map(|name| format!("[{name}]"));
    }
    let name = name.unwrap_or_default();
    let function_proto = vm.translate_intrinsic(vm.realm.function_proto, vm.realm_id, 0);
    let mut b = Builder {
        function_proto,
        realm: 0,
        ..Builder::of_current_realm(vm)
    };
    let function = b.native(native)?;
    if !getter {
        b.function_properties(function, &name, native_length(native))?;
        return Ok(Value::object(function));
    }
    b.function_properties(function, &format!("get {name}"), native_length(native))?;
    let kind = Kind::Accessor {
        get: function.0,
        set: NO_OBJECT,
    };
    Ok(Value::object(b.heap.alloc_object(Value::NULL, kind)?))
}

/// Date.prototype.toTemporalInstant, which only a realm with Temporal has.
#[cfg(feature = "temporal")]
pub(crate) fn date_to_temporal_instant(vm: &mut Vm) -> Result<ObjRef, Fault> {
    let op = crate::temporal::Op::DateToTemporalInstant;
    Builder::of_current_realm(vm).temporal_function(op, "toTemporalInstant")
}

/// Creates the Temporal object of the current realm. Returns it and the prototype of each class.
#[cfg(feature = "temporal")]
pub(crate) fn temporal_namespace(
    vm: &mut Vm,
) -> Result<(ObjRef, [ObjRef; crate::temporal::CLASS_COUNT]), Fault> {
    use crate::temporal::CLASSES;
    let object_proto = vm.realm.object_proto;
    let mut b = Builder::of_current_realm(vm);
    let namespace = b.object(object_proto)?;
    let tag = b.string("Temporal")?;
    b.heap
        .add_property_with(namespace, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;
    let mut protos = [object_proto; crate::temporal::CLASS_COUNT];
    for (class, slot) in CLASSES.iter().zip(protos.iter_mut()) {
        let proto = b.object(object_proto)?;
        *slot = proto;
        let constructor = b.temporal_function(class.constructor, class.name)?;
        b.define(namespace, class.name, Value::object(constructor))?;
        b.heap
            .add_property_with(constructor, names::PROTOTYPE, Value::object(proto), 0)?;
        b.heap.add_property_with(
            proto,
            names::CONSTRUCTOR,
            Value::object(constructor),
            ATTR_WRITABLE | ATTR_CONFIGURABLE,
        )?;
        for &(name, op) in class.statics {
            let function = b.temporal_function(op, name)?;
            b.define(constructor, name, Value::object(function))?;
        }
        for &(name, op) in class.getters {
            let getter = b.temporal_function(op, &format!("get {name}"))?;
            b.define_getter(proto, name, getter)?;
        }
        for &(name, op) in class.methods {
            let function = b.temporal_function(op, name)?;
            b.define(proto, name, Value::object(function))?;
        }
        let tag = b.string(&format!("Temporal.{}", class.name))?;
        b.heap
            .add_property_with(proto, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;
    }
    let now = b.object(object_proto)?;
    for (name, op) in crate::temporal::NOW_FUNCTIONS {
        let function = b.temporal_function(op, name)?;
        b.define(now, name, Value::object(function))?;
    }
    let tag = b.string("Temporal.Now")?;
    b.heap
        .add_property_with(now, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;
    b.define(namespace, "Now", Value::object(now))?;
    Ok((namespace, protos))
}

/// Creates the Intl object of the current realm. Returns it and the prototype of each class.
#[cfg(feature = "intl")]
pub(crate) fn intl_namespace(
    vm: &mut Vm,
) -> Result<(ObjRef, [ObjRef; crate::intl::PROTO_COUNT]), Fault> {
    let object_proto = vm.realm.object_proto;
    let iterator_proto = vm.realm.iterator_proto;
    let mut b = Builder::of_current_realm(vm);
    let namespace = b.object(object_proto)?;
    let tag = b.string("Intl")?;
    b.heap
        .add_property_with(namespace, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;
    for &(name, op) in crate::intl::FUNCTIONS {
        let function = b.intl_function(op, name)?;
        b.define(namespace, name, Value::object(function))?;
    }
    let mut protos = [object_proto; crate::intl::PROTO_COUNT];
    for (class, slot) in crate::intl::CLASSES.iter().zip(protos.iter_mut()) {
        let proto = b.object(object_proto)?;
        *slot = proto;
        let constructor = b.intl_function(class.constructor, class.name)?;
        b.define(namespace, class.name, Value::object(constructor))?;
        b.heap
            .add_property_with(constructor, names::PROTOTYPE, Value::object(proto), 0)?;
        b.heap.add_property_with(
            proto,
            names::CONSTRUCTOR,
            Value::object(constructor),
            ATTR_WRITABLE | ATTR_CONFIGURABLE,
        )?;
        for &(name, op) in class.statics {
            let function = b.intl_function(op, name)?;
            b.define(constructor, name, Value::object(function))?;
        }
        for &(name, op) in class.getters {
            let getter = b.intl_function(op, &format!("get {name}"))?;
            b.define_getter(proto, name, getter)?;
        }
        for &(name, op) in class.methods {
            let function = b.intl_function(op, name)?;
            b.define(proto, name, Value::object(function))?;
        }
        let tag = b.string(&format!("Intl.{}", class.name))?;
        b.heap
            .add_property_with(proto, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;
    }
    // %SegmentsPrototype% and %SegmentIteratorPrototype%.
    let segments = b.object(object_proto)?;
    let containing = b.intl_function(crate::intl::Op::SegmentsContaining, "containing")?;
    b.define(segments, "containing", Value::object(containing))?;
    let iterator = b.intl_function(crate::intl::Op::SegmentsIterator, "[Symbol.iterator]")?;
    let attributes = ATTR_WRITABLE | ATTR_CONFIGURABLE;
    b.heap.add_property_with(
        segments,
        names::ITERATOR,
        Value::object(iterator),
        attributes,
    )?;
    protos[usize::from(crate::intl::SEGMENTS)] = segments;
    let iterator = b.object(iterator_proto)?;
    let next = b.intl_function(crate::intl::Op::SegmentIteratorNext, "next")?;
    b.define(iterator, "next", Value::object(next))?;
    let tag = b.string("Segmenter String Iterator")?;
    b.heap
        .add_property_with(iterator, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;
    protos[usize::from(crate::intl::SEGMENT_ITERATOR)] = iterator;
    Ok((namespace, protos))
}

/// Creates the intrinsics and global object of a realm, whose built-in functions record `realm`
/// as their realm.
pub fn create_realm(heap: &mut Heap, realm: u16) -> Result<Realm, Fault> {
    if realm == 0 {
        heap.expect_realm();
    }
    let object_proto = heap.alloc_object(Value::NULL, Kind::Ordinary)?;
    let function_proto = heap.alloc_object(
        Value::object(object_proto),
        Kind::Native(Native::Noop as u16, realm),
    )?;
    let mut b = Builder {
        heap,
        function_proto,
        realm,
        native_shape: None,
        frequent_names: [Value::UNDEFINED; 16],
        property_atoms: [u32::MAX; BOOTSTRAP_ATOM_CACHE_SLOTS],
    };
    // Array.prototype is itself an array exotic object with length zero.
    let array_proto = b
        .heap
        .alloc_object(Value::object(object_proto), Kind::Array)?;
    // String.prototype, Number.prototype and Boolean.prototype are wrappers of "", 0 and false.
    let empty = b.string("")?;
    let string_proto = b
        .heap
        .alloc_object(Value::object(object_proto), Kind::wrapper(empty))?;
    b.heap
        .add_property_with(string_proto, names::LENGTH, Value::number(0.0), 0)?;
    let error_proto = b.object(object_proto)?;
    let type_error_proto = b.object(error_proto)?;
    let range_error_proto = b.object(error_proto)?;
    let reference_error_proto = b.object(error_proto)?;
    let syntax_error_proto = b.object(error_proto)?;
    let eval_error_proto = b.object(error_proto)?;
    let uri_error_proto = b.object(error_proto)?;
    let aggregate_error_proto = b.object(error_proto)?;
    let suppressed_error_proto = b.object(error_proto)?;
    let number_proto = b.heap.alloc_object(
        Value::object(object_proto),
        Kind::wrapper(Value::number(0.0)),
    )?;
    let boolean_proto = b.heap.alloc_object(
        Value::object(object_proto),
        Kind::wrapper(Value::bool(false)),
    )?;
    let global = b.object(object_proto)?;
    // It would get too many properties for a shape anyway.
    b.heap.convert_to_dictionary(global)?;
    b.heap.reserve_properties(global, 80)?;

    let reflect = b.object(object_proto)?;
    b.define(global, "Reflect", Value::object(reflect))?;
    for (name, id) in [
        ("apply", Native::ReflectApply),
        ("construct", Native::ReflectConstruct),
        ("defineProperty", Native::ReflectDefineProperty),
        ("deleteProperty", Native::ReflectDeleteProperty),
        ("get", Native::ReflectGet),
        (
            "getOwnPropertyDescriptor",
            Native::ReflectGetOwnPropertyDescriptor,
        ),
        ("getPrototypeOf", Native::ReflectGetPrototypeOf),
        ("has", Native::ReflectHas),
        ("ownKeys", Native::ReflectOwnKeys),
        ("set", Native::ReflectSet),
        ("setPrototypeOf", Native::ReflectSetPrototypeOf),
        ("preventExtensions", Native::ReflectPreventExtensions),
        ("isExtensible", Native::ReflectIsExtensible),
    ] {
        b.method(reflect, name, id)?;
    }
    let tag = b.string("Reflect")?;
    b.heap
        .add_property_with(reflect, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;
    let json = b.object(object_proto)?;
    b.define(global, "JSON", Value::object(json))?;
    b.method(json, "parse", Native::JsonParse)?;
    b.method(json, "stringify", Native::JsonStringify)?;
    b.method(json, "rawJSON", Native::JsonRawJson)?;
    b.method(json, "isRawJSON", Native::JsonIsRawJson)?;
    let tag = b.string("JSON")?;
    b.heap
        .add_property_with(json, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;
    let symbol_proto = b.object(object_proto)?;
    let symbol_ctor = b.constructor(global, "Symbol", Native::SymbolCtor, symbol_proto)?;
    b.method(symbol_ctor, "for", Native::SymbolFor)?;
    b.method(symbol_ctor, "keyFor", Native::SymbolKeyFor)?;
    for (name, atom) in [
        ("asyncIterator", names::ASYNC_ITERATOR),
        ("dispose", names::DISPOSE),
        ("asyncDispose", names::ASYNC_DISPOSE),
        ("hasInstance", names::HAS_INSTANCE),
        ("isConcatSpreadable", names::IS_CONCAT_SPREADABLE),
        ("iterator", names::ITERATOR),
        ("match", names::MATCH),
        ("matchAll", names::MATCH_ALL),
        ("replace", names::REPLACE),
        ("search", names::SEARCH),
        ("species", names::SPECIES),
        ("split", names::SPLIT),
        ("toPrimitive", names::TO_PRIMITIVE),
        ("toStringTag", names::TO_STRING_TAG),
        ("unscopables", names::UNSCOPABLES),
    ] {
        b.define_with(symbol_ctor, name, Value::symbol(atom.0), 0)?;
    }
    b.method(symbol_proto, "toString", Native::SymbolToString)?;
    b.method(symbol_proto, "valueOf", Native::SymbolValueOf)?;
    b.symbol_method_with(
        symbol_proto,
        names::TO_PRIMITIVE,
        "[Symbol.toPrimitive]",
        Native::SymbolToPrimitive,
        ATTR_CONFIGURABLE,
    )?;
    let iterator_proto = b.object(object_proto)?;
    b.accessor_under(
        iterator_proto,
        names::TO_STRING_TAG,
        "[Symbol.toStringTag]",
        Native::IteratorTagGet,
        Some(Native::IteratorTagSet),
    )?;
    b.symbol_method(
        iterator_proto,
        names::ITERATOR,
        "[Symbol.iterator]",
        Native::IteratorSelf,
    )?;
    let iterator_ctor = b.function(global, "Iterator", Native::IteratorCtor)?;
    b.define_with(iterator_ctor, "prototype", Value::object(iterator_proto), 0)?;
    b.method(iterator_ctor, "from", Native::IteratorFrom)?;
    b.method(iterator_ctor, "concat", Native::IteratorConcat)?;
    b.method(iterator_ctor, "zip", Native::IteratorZip)?;
    b.method(iterator_ctor, "zipKeyed", Native::IteratorZipKeyed)?;
    b.accessor_under(
        iterator_proto,
        names::CONSTRUCTOR,
        "constructor",
        Native::IteratorCtorGet,
        Some(Native::IteratorCtorSet),
    )?;
    b.method(iterator_proto, "map", Native::IteratorMap)?;
    b.method(iterator_proto, "filter", Native::IteratorFilter)?;
    b.method(iterator_proto, "take", Native::IteratorTake)?;
    b.method(iterator_proto, "drop", Native::IteratorDrop)?;
    b.method(iterator_proto, "flatMap", Native::IteratorFlatMap)?;
    b.method(iterator_proto, "reduce", Native::IteratorReduce)?;
    b.method(iterator_proto, "toArray", Native::IteratorToArray)?;
    b.method(iterator_proto, "forEach", Native::IteratorForEach)?;
    b.method(iterator_proto, "some", Native::IteratorSome)?;
    b.method(iterator_proto, "every", Native::IteratorEvery)?;
    b.method(iterator_proto, "find", Native::IteratorFind)?;
    b.method(iterator_proto, "join", Native::IteratorJoin)?;
    b.method(iterator_proto, "includes", Native::IteratorIncludes)?;
    b.method(iterator_proto, "chunks", Native::IteratorChunks)?;
    b.method(iterator_proto, "windows", Native::IteratorWindows)?;
    b.symbol_method(
        iterator_proto,
        names::DISPOSE,
        "[Symbol.dispose]",
        Native::IteratorDispose,
    )?;
    let iterator_helper_proto = b.object(iterator_proto)?;
    b.method(iterator_helper_proto, "next", Native::IteratorHelperNext)?;
    b.method(
        iterator_helper_proto,
        "return",
        Native::IteratorHelperReturn,
    )?;
    let tag = b.string("Iterator Helper")?;
    b.heap.add_property_with(
        iterator_helper_proto,
        names::TO_STRING_TAG,
        tag,
        ATTR_CONFIGURABLE,
    )?;
    let wrap_iterator_proto = b.object(iterator_proto)?;
    b.method(wrap_iterator_proto, "next", Native::IteratorWrapNext)?;
    b.method(wrap_iterator_proto, "return", Native::IteratorWrapReturn)?;
    let generator_proto = b.object(iterator_proto)?;
    let generator_function_proto = b.object(function_proto)?;
    let tag = b.string("GeneratorFunction")?;
    b.heap.add_property_with(
        generator_function_proto,
        names::TO_STRING_TAG,
        tag,
        ATTR_CONFIGURABLE,
    )?;
    b.heap.add_property_with(
        generator_function_proto,
        names::PROTOTYPE,
        Value::object(generator_proto),
        ATTR_CONFIGURABLE,
    )?;
    b.heap.add_property_with(
        generator_proto,
        names::CONSTRUCTOR,
        Value::object(generator_function_proto),
        ATTR_CONFIGURABLE,
    )?;
    let async_function_proto = b.object(function_proto)?;
    let tag = b.string("AsyncFunction")?;
    b.heap.add_property_with(
        async_function_proto,
        names::TO_STRING_TAG,
        tag,
        ATTR_CONFIGURABLE,
    )?;
    b.method(generator_proto, "next", Native::GeneratorNext)?;
    b.method(generator_proto, "return", Native::GeneratorReturn)?;
    b.method(generator_proto, "throw", Native::GeneratorThrow)?;
    let tag = b.string("Generator")?;
    b.heap.add_property_with(
        generator_proto,
        names::TO_STRING_TAG,
        tag,
        ATTR_CONFIGURABLE,
    )?;
    let async_iterator_proto = b.object(object_proto)?;
    b.symbol_method(
        async_iterator_proto,
        names::ASYNC_ITERATOR,
        "[Symbol.asyncIterator]",
        Native::IteratorSelf,
    )?;
    b.symbol_method(
        async_iterator_proto,
        names::ASYNC_DISPOSE,
        "[Symbol.asyncDispose]",
        Native::AsyncIteratorDispose,
    )?;
    let async_generator_proto = b.object(async_iterator_proto)?;
    let async_generator_function_proto = b.object(function_proto)?;
    let tag = b.string("AsyncGeneratorFunction")?;
    b.heap.add_property_with(
        async_generator_function_proto,
        names::TO_STRING_TAG,
        tag,
        ATTR_CONFIGURABLE,
    )?;
    b.heap.add_property_with(
        async_generator_function_proto,
        names::PROTOTYPE,
        Value::object(async_generator_proto),
        ATTR_CONFIGURABLE,
    )?;
    b.heap.add_property_with(
        async_generator_proto,
        names::CONSTRUCTOR,
        Value::object(async_generator_function_proto),
        ATTR_CONFIGURABLE,
    )?;
    b.method(async_generator_proto, "next", Native::AsyncGeneratorNext)?;
    b.method(
        async_generator_proto,
        "return",
        Native::AsyncGeneratorReturn,
    )?;
    b.method(async_generator_proto, "throw", Native::AsyncGeneratorThrow)?;
    let async_from_sync_proto = b.object(async_iterator_proto)?;
    b.method(async_from_sync_proto, "next", Native::AsyncFromSyncNext)?;
    b.method(async_from_sync_proto, "return", Native::AsyncFromSyncReturn)?;
    b.method(async_from_sync_proto, "throw", Native::AsyncFromSyncThrow)?;
    let tag = b.string("AsyncGenerator")?;
    b.heap.add_property_with(
        async_generator_proto,
        names::TO_STRING_TAG,
        tag,
        ATTR_CONFIGURABLE,
    )?;
    let promise_proto = b.object(object_proto)?;
    let promise_ctor = b.constructor(global, "Promise", Native::PromiseCtor, promise_proto)?;
    b.accessor_under(
        promise_ctor,
        names::SPECIES,
        "[Symbol.species]",
        Native::ArrayGetSpecies,
        None,
    )?;
    b.method(promise_ctor, "withResolvers", Native::PromiseWithResolvers)?;
    b.method(promise_ctor, "try", Native::PromiseTry)?;
    b.method(promise_ctor, "resolve", Native::PromiseResolve)?;
    b.method(promise_ctor, "reject", Native::PromiseReject)?;
    b.method(promise_ctor, "all", Native::PromiseAll)?;
    b.method(promise_ctor, "race", Native::PromiseRace)?;
    b.method(promise_ctor, "allSettled", Native::PromiseAllSettled)?;
    b.method(promise_ctor, "allKeyed", Native::PromiseAllKeyed)?;
    b.method(
        promise_ctor,
        "allSettledKeyed",
        Native::PromiseAllSettledKeyed,
    )?;
    b.method(promise_ctor, "any", Native::PromiseAny)?;
    b.method(promise_proto, "then", Native::PromiseThen)?;
    b.method(promise_proto, "catch", Native::PromiseCatch)?;
    b.method(promise_proto, "finally", Native::PromiseFinally)?;
    let tag = b.string("Promise")?;
    b.heap
        .add_property_with(promise_proto, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;
    let job_queue = b
        .heap
        .alloc_object(Value::object(array_proto), Kind::Array)?;
    let date_proto = b.object(object_proto)?;
    let date_ctor = b.constructor(global, "Date", Native::DateCtor, date_proto)?;
    b.method(date_ctor, "now", Native::DateNow)?;
    b.method(date_ctor, "parse", Native::DateParse)?;
    b.method(date_ctor, "UTC", Native::DateUtc)?;
    b.method(date_proto, "getTime", Native::DateGetTime)?;
    b.method(date_proto, "getFullYear", Native::DateGetFullYear)?;
    b.method(date_proto, "getUTCFullYear", Native::DateGetUtcFullYear)?;
    b.method(date_proto, "getMonth", Native::DateGetMonth)?;
    b.method(date_proto, "getUTCMonth", Native::DateGetUtcMonth)?;
    b.method(date_proto, "getDate", Native::DateGetDate)?;
    b.method(date_proto, "getUTCDate", Native::DateGetUtcDate)?;
    b.method(date_proto, "getDay", Native::DateGetDay)?;
    b.method(date_proto, "getUTCDay", Native::DateGetUtcDay)?;
    b.method(date_proto, "getHours", Native::DateGetHours)?;
    b.method(date_proto, "getUTCHours", Native::DateGetUtcHours)?;
    b.method(date_proto, "getMinutes", Native::DateGetMinutes)?;
    b.method(date_proto, "getUTCMinutes", Native::DateGetUtcMinutes)?;
    b.method(date_proto, "getSeconds", Native::DateGetSeconds)?;
    b.method(date_proto, "getUTCSeconds", Native::DateGetUtcSeconds)?;
    b.method(date_proto, "getMilliseconds", Native::DateGetMilliseconds)?;
    b.method(
        date_proto,
        "getUTCMilliseconds",
        Native::DateGetUtcMilliseconds,
    )?;
    b.method(
        date_proto,
        "getTimezoneOffset",
        Native::DateGetTimezoneOffset,
    )?;
    b.method(date_proto, "getYear", Native::DateGetYear)?;
    b.method(date_proto, "setTime", Native::DateSetTime)?;
    b.method(date_proto, "setFullYear", Native::DateSetFullYear)?;
    b.method(date_proto, "setUTCFullYear", Native::DateSetUtcFullYear)?;
    b.method(date_proto, "setMonth", Native::DateSetMonth)?;
    b.method(date_proto, "setUTCMonth", Native::DateSetUtcMonth)?;
    b.method(date_proto, "setDate", Native::DateSetDate)?;
    b.method(date_proto, "setUTCDate", Native::DateSetUtcDate)?;
    b.method(date_proto, "setHours", Native::DateSetHours)?;
    b.method(date_proto, "setUTCHours", Native::DateSetUtcHours)?;
    b.method(date_proto, "setMinutes", Native::DateSetMinutes)?;
    b.method(date_proto, "setUTCMinutes", Native::DateSetUtcMinutes)?;
    b.method(date_proto, "setSeconds", Native::DateSetSeconds)?;
    b.method(date_proto, "setUTCSeconds", Native::DateSetUtcSeconds)?;
    b.method(date_proto, "setMilliseconds", Native::DateSetMilliseconds)?;
    b.method(
        date_proto,
        "setUTCMilliseconds",
        Native::DateSetUtcMilliseconds,
    )?;
    b.method(date_proto, "toString", Native::DateToString)?;
    b.method(date_proto, "toDateString", Native::DateToDateString)?;
    b.method(date_proto, "toTimeString", Native::DateToTimeString)?;
    b.method(date_proto, "toISOString", Native::DateToIsoString)?;
    let to_utc_string = b.function(date_proto, "toUTCString", Native::DateToUtcString)?;
    b.method(date_proto, "toJSON", Native::DateToJson)?;
    b.method(date_proto, "toLocaleString", Native::DateToLocaleString)?;
    b.method(
        date_proto,
        "toLocaleDateString",
        Native::DateToLocaleDateString,
    )?;
    b.method(
        date_proto,
        "toLocaleTimeString",
        Native::DateToLocaleTimeString,
    )?;
    b.symbol_method_with(
        date_proto,
        names::TO_PRIMITIVE,
        "[Symbol.toPrimitive]",
        Native::DateToPrimitive,
        ATTR_CONFIGURABLE,
    )?;
    b.method(date_proto, "valueOf", Native::DateGetTime)?;
    // Annex B.2.3: setYear, and toGMTString as the toUTCString function object.
    b.method(date_proto, "setYear", Native::DateSetYear)?;
    b.define(date_proto, "toGMTString", Value::object(to_utc_string))?;
    let regexp_proto = b.object(object_proto)?;
    let regexp_ctor = b.constructor(global, "RegExp", Native::RegExpCtor, regexp_proto)?;
    b.method(regexp_ctor, "escape", Native::RegExpEscape)?;
    // The legacy static properties of %RegExp% (Annex B, RegExp legacy features).
    for name in ["input", "$_"] {
        b.accessor(
            regexp_ctor,
            name,
            Native::RegExpLegacyInput,
            Some(Native::RegExpLegacyInputSet),
        )?;
    }
    let statics = [
        ("lastMatch", "$&", Native::RegExpLegacyLastMatch),
        ("lastParen", "$+", Native::RegExpLegacyLastParen),
        ("leftContext", "$`", Native::RegExpLegacyLeftContext),
        ("rightContext", "$'", Native::RegExpLegacyRightContext),
    ];
    for (name, alias, id) in statics {
        b.getter(regexp_ctor, name, id)?;
        b.getter(regexp_ctor, alias, id)?;
    }
    let parens = [
        ("$1", Native::RegExpLegacyParen1),
        ("$2", Native::RegExpLegacyParen2),
        ("$3", Native::RegExpLegacyParen3),
        ("$4", Native::RegExpLegacyParen4),
        ("$5", Native::RegExpLegacyParen5),
        ("$6", Native::RegExpLegacyParen6),
        ("$7", Native::RegExpLegacyParen7),
        ("$8", Native::RegExpLegacyParen8),
        ("$9", Native::RegExpLegacyParen9),
    ];
    for (name, id) in parens {
        b.getter(regexp_ctor, name, id)?;
    }
    b.accessor_under(
        regexp_ctor,
        names::SPECIES,
        "[Symbol.species]",
        Native::ArrayGetSpecies,
        None,
    )?;
    b.method(regexp_proto, "exec", Native::RegExpExec)?;
    b.method(regexp_proto, "compile", Native::RegExpCompile)?;
    b.method(regexp_proto, "test", Native::RegExpTest)?;
    b.method(regexp_proto, "toString", Native::RegExpToString)?;
    b.getter(regexp_proto, "source", Native::RegExpGetSource)?;
    b.getter(regexp_proto, "flags", Native::RegExpGetFlags)?;
    b.getter(regexp_proto, "global", Native::RegExpGetGlobal)?;
    b.getter(regexp_proto, "ignoreCase", Native::RegExpGetIgnoreCase)?;
    b.getter(regexp_proto, "multiline", Native::RegExpGetMultiline)?;
    b.getter(regexp_proto, "dotAll", Native::RegExpGetDotAll)?;
    b.getter(regexp_proto, "unicode", Native::RegExpGetUnicode)?;
    b.getter(regexp_proto, "unicodeSets", Native::RegExpGetUnicodeSets)?;
    b.getter(regexp_proto, "sticky", Native::RegExpGetSticky)?;
    b.getter(regexp_proto, "hasIndices", Native::RegExpGetHasIndices)?;
    b.symbol_method(
        regexp_proto,
        names::MATCH,
        "[Symbol.match]",
        Native::RegExpSymbolMatch,
    )?;
    b.symbol_method(
        regexp_proto,
        names::REPLACE,
        "[Symbol.replace]",
        Native::RegExpSymbolReplace,
    )?;
    b.symbol_method(
        regexp_proto,
        names::SEARCH,
        "[Symbol.search]",
        Native::RegExpSymbolSearch,
    )?;
    b.symbol_method(
        regexp_proto,
        names::SPLIT,
        "[Symbol.split]",
        Native::RegExpSymbolSplit,
    )?;
    b.symbol_method(
        regexp_proto,
        names::MATCH_ALL,
        "[Symbol.matchAll]",
        Native::RegExpSymbolMatchAll,
    )?;
    let regexp_string_iterator_proto = b.object(iterator_proto)?;
    b.method(
        regexp_string_iterator_proto,
        "next",
        Native::RegExpStringIteratorNext,
    )?;
    let tag = b.string("RegExp String Iterator")?;
    b.heap.add_property_with(
        regexp_string_iterator_proto,
        names::TO_STRING_TAG,
        tag,
        ATTR_CONFIGURABLE,
    )?;
    b.method(string_proto, "match", Native::StringMatch)?;
    b.method(string_proto, "search", Native::StringSearch)?;
    b.method(string_proto, "replace", Native::StringReplace)?;
    b.method(string_proto, "replaceAll", Native::StringReplaceAll)?;
    b.method(string_proto, "split", Native::StringSplit)?;
    let array_iterator_proto = b.object(iterator_proto)?;
    b.method(array_iterator_proto, "next", Native::ArrayIteratorNext)?;
    b.symbol_method(
        array_iterator_proto,
        names::ITERATOR,
        "[Symbol.iterator]",
        Native::IteratorSelf,
    )?;
    let tag = b.string("Array Iterator")?;
    b.heap.add_property_with(
        array_iterator_proto,
        names::TO_STRING_TAG,
        tag,
        ATTR_CONFIGURABLE,
    )?;
    let values = b.function(array_proto, "values", Native::ArrayValues)?;
    b.heap.add_property_with(
        array_proto,
        names::ITERATOR,
        Value::object(values),
        ATTR_WRITABLE | ATTR_CONFIGURABLE,
    )?;
    b.method(array_proto, "keys", Native::ArrayKeys)?;
    b.method(array_proto, "entries", Native::ArrayEntries)?;
    let unscopables = b.heap.alloc_object(Value::NULL, Kind::Ordinary)?;
    for name in [
        "at",
        "copyWithin",
        "entries",
        "fill",
        "find",
        "findIndex",
        "findLast",
        "findLastIndex",
        "flat",
        "flatMap",
        "includes",
        "keys",
        "toReversed",
        "toSorted",
        "toSpliced",
        "values",
    ] {
        b.define_with(unscopables, name, Value::TRUE, ATTR_DEFAULT)?;
    }
    b.heap.add_property_with(
        array_proto,
        names::UNSCOPABLES,
        Value::object(unscopables),
        ATTR_CONFIGURABLE,
    )?;
    b.getter(symbol_proto, "description", Native::SymbolDescription)?;
    let tag = b.string("Symbol")?;
    b.heap
        .add_property_with(symbol_proto, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;
    b.define(global, "globalThis", Value::object(global))?;
    let object_ctor = b.constructor(global, "Object", Native::ObjectCtor, object_proto)?;
    b.method(object_ctor, "hasOwn", Native::ObjectHasOwn)?;
    b.method(object_ctor, "is", Native::ObjectIs)?;
    b.method(object_ctor, "fromEntries", Native::ObjectFromEntries)?;
    b.method(object_ctor, "groupBy", Native::ObjectGroupBy)?;
    b.method(
        object_ctor,
        "getOwnPropertySymbols",
        Native::ObjectGetOwnPropertySymbols,
    )?;
    b.method(
        object_ctor,
        "preventExtensions",
        Native::ObjectPreventExtensions,
    )?;
    b.method(object_ctor, "isExtensible", Native::ObjectIsExtensible)?;
    b.method(object_ctor, "freeze", Native::ObjectFreeze)?;
    b.method(object_ctor, "isFrozen", Native::ObjectIsFrozen)?;
    b.method(object_ctor, "seal", Native::ObjectSeal)?;
    b.method(object_ctor, "isSealed", Native::ObjectIsSealed)?;
    b.accessor(
        object_proto,
        "__proto__",
        Native::ObjectProtoGet,
        Some(Native::ObjectProtoSet),
    )?;
    b.method(object_proto, "__defineGetter__", Native::ObjectDefineGetter)?;
    b.method(object_proto, "__defineSetter__", Native::ObjectDefineSetter)?;
    b.method(object_proto, "__lookupGetter__", Native::ObjectLookupGetter)?;
    b.method(object_proto, "__lookupSetter__", Native::ObjectLookupSetter)?;
    b.method(object_ctor, "keys", Native::ObjectKeys)?;
    b.method(
        object_ctor,
        "getOwnPropertyNames",
        Native::ObjectGetOwnPropertyNames,
    )?;
    b.method(
        object_ctor,
        "getOwnPropertyDescriptor",
        Native::ObjectGetOwnPropertyDescriptor,
    )?;
    b.method(object_ctor, "defineProperty", Native::ObjectDefineProperty)?;
    b.method(object_ctor, "create", Native::ObjectCreate)?;
    b.method(object_ctor, "getPrototypeOf", Native::ObjectGetPrototypeOf)?;
    b.method(object_ctor, "setPrototypeOf", Native::ObjectSetPrototypeOf)?;
    b.method(
        object_ctor,
        "defineProperties",
        Native::ObjectDefineProperties,
    )?;
    b.method(
        object_ctor,
        "getOwnPropertyDescriptors",
        Native::ObjectGetOwnPropertyDescriptors,
    )?;
    b.method(object_ctor, "values", Native::ObjectValues)?;
    b.method(object_ctor, "entries", Native::ObjectEntries)?;
    b.method(object_ctor, "assign", Native::ObjectAssign)?;
    b.method(object_proto, "toString", Native::ObjectToString)?;
    b.method(object_proto, "valueOf", Native::ObjectValueOf)?;
    b.method(object_proto, "hasOwnProperty", Native::ObjectHasOwnProperty)?;
    b.method(object_proto, "isPrototypeOf", Native::ObjectIsPrototypeOf)?;
    b.method(object_proto, "toLocaleString", Native::ObjectToLocaleString)?;
    b.method(
        object_proto,
        "propertyIsEnumerable",
        Native::ObjectPropertyIsEnumerable,
    )?;
    // Function.prototype's length and name come first, length before name, as CreateBuiltinFunction
    // sets them.
    b.heap.add_property_with(
        function_proto,
        names::LENGTH,
        Value::number(0.0),
        ATTR_CONFIGURABLE,
    )?;
    let empty_name = b.string("")?;
    b.heap
        .add_property_with(function_proto, names::NAME, empty_name, ATTR_CONFIGURABLE)?;
    b.method(function_proto, "call", Native::FunctionCall)?;
    b.method(function_proto, "toString", Native::FunctionToString)?;
    b.method(function_proto, "apply", Native::FunctionApply)?;
    b.method(function_proto, "bind", Native::FunctionBind)?;
    // %ThrowTypeError%: one function, shared by the restricted `caller` and `arguments` accessors.
    let has_instance = b.native(Native::FunctionHasInstance)?;
    b.function_properties(has_instance, "[Symbol.hasInstance]", 1)?;
    b.heap.add_property_with(
        function_proto,
        names::HAS_INSTANCE,
        Value::object(has_instance),
        0,
    )?;
    let thrower = b.native(Native::ThrowTypeError)?;
    // %ThrowTypeError% has a fixed length and name, and it is not extensible.
    let empty = b.string("")?;
    b.heap
        .add_property_with(thrower, names::LENGTH, Value::number(0.0), 0)?;
    b.heap.add_property_with(thrower, names::NAME, empty, 0)?;
    b.heap.object_mut(thrower)?.set_non_extensible();
    for name in ["caller", "arguments"] {
        let key = b.heap.intern_str(name)?;
        let pair = b.heap.alloc_object(
            Value::NULL,
            Kind::Accessor {
                get: thrower.0,
                set: thrower.0,
            },
        )?;
        b.heap.add_property_with(
            function_proto,
            key,
            Value::object(pair),
            ATTR_ACCESSOR | ATTR_CONFIGURABLE,
        )?;
    }
    // Explicit resource management: DisposableStack and the methods of its prototype.
    let disposable_stack_proto = b.object(object_proto)?;
    b.constructor(
        global,
        "DisposableStack",
        Native::DisposableStackCtor,
        disposable_stack_proto,
    )?;
    b.method(
        disposable_stack_proto,
        "adopt",
        Native::DisposableStackAdopt,
    )?;
    b.method(
        disposable_stack_proto,
        "defer",
        Native::DisposableStackDefer,
    )?;
    b.method(disposable_stack_proto, "use", Native::DisposableStackUse)?;
    b.method(disposable_stack_proto, "move", Native::DisposableStackMove)?;
    let dispose = b.function(
        disposable_stack_proto,
        "dispose",
        Native::DisposableStackDispose,
    )?;
    b.heap.add_property_with(
        disposable_stack_proto,
        names::DISPOSE,
        Value::object(dispose),
        ATTR_WRITABLE | ATTR_CONFIGURABLE,
    )?;
    b.accessor(
        disposable_stack_proto,
        "disposed",
        Native::DisposableStackDisposed,
        None,
    )?;
    let tag = b.string("DisposableStack")?;
    b.heap.add_property_with(
        disposable_stack_proto,
        names::TO_STRING_TAG,
        tag,
        ATTR_CONFIGURABLE,
    )?;
    // AsyncDisposableStack: the same shape, with disposeAsync and Symbol.asyncDispose.
    let async_disposable_stack_proto = b.object(object_proto)?;
    b.constructor(
        global,
        "AsyncDisposableStack",
        Native::AsyncDisposableStackCtor,
        async_disposable_stack_proto,
    )?;
    b.method(
        async_disposable_stack_proto,
        "adopt",
        Native::AsyncDisposableStackAdopt,
    )?;
    b.method(
        async_disposable_stack_proto,
        "defer",
        Native::AsyncDisposableStackDefer,
    )?;
    b.method(
        async_disposable_stack_proto,
        "use",
        Native::AsyncDisposableStackUse,
    )?;
    b.method(
        async_disposable_stack_proto,
        "move",
        Native::AsyncDisposableStackMove,
    )?;
    let dispose_async = b.function(
        async_disposable_stack_proto,
        "disposeAsync",
        Native::AsyncDisposableStackDisposeAsync,
    )?;
    b.heap.add_property_with(
        async_disposable_stack_proto,
        names::ASYNC_DISPOSE,
        Value::object(dispose_async),
        ATTR_WRITABLE | ATTR_CONFIGURABLE,
    )?;
    b.accessor(
        async_disposable_stack_proto,
        "disposed",
        Native::AsyncDisposableStackDisposed,
        None,
    )?;
    let async_tag = b.string("AsyncDisposableStack")?;
    b.heap.add_property_with(
        async_disposable_stack_proto,
        names::TO_STRING_TAG,
        async_tag,
        ATTR_CONFIGURABLE,
    )?;
    let function_ctor = b.constructor(global, "Function", Native::FunctionCtor, function_proto)?;
    // %GeneratorFunction% and %AsyncFunction% are reached through their prototypes, not globals.
    for (native, name, proto) in [
        (
            Native::GeneratorFunctionCtor,
            "GeneratorFunction",
            generator_function_proto,
        ),
        (
            Native::AsyncFunctionCtor,
            "AsyncFunction",
            async_function_proto,
        ),
        (
            Native::AsyncGeneratorFunctionCtor,
            "AsyncGeneratorFunction",
            async_generator_function_proto,
        ),
    ] {
        let ctor = b.native(native)?;
        b.function_properties(ctor, name, 1)?;
        b.heap
            .object_mut(ctor)?
            .set_proto(Value::object(function_ctor));
        b.heap
            .add_property_with(ctor, names::PROTOTYPE, Value::object(proto), 0)?;
        b.heap.add_property_with(
            proto,
            names::CONSTRUCTOR,
            Value::object(ctor),
            ATTR_CONFIGURABLE,
        )?;
    }

    let array_ctor = b.constructor(global, "Array", Native::ArrayCtor, array_proto)?;
    b.method(array_ctor, "isArray", Native::ArrayIsArray)?;
    b.accessor_under(
        array_ctor,
        names::SPECIES,
        "[Symbol.species]",
        Native::ArrayGetSpecies,
        None,
    )?;
    b.method(array_ctor, "from", Native::ArrayFrom)?;
    b.method(array_proto, "push", Native::ArrayPush)?;
    b.method(array_proto, "pop", Native::ArrayPop)?;
    b.method(array_proto, "join", Native::ArrayJoin)?;
    b.method(array_proto, "toLocaleString", Native::ArrayToLocaleString)?;
    let proxy_ctor = b.function(global, "Proxy", Native::ProxyCtor)?;
    b.method(proxy_ctor, "revocable", Native::ProxyRevocable)?;
    b.method(array_proto, "indexOf", Native::ArrayIndexOf)?;
    b.method(array_proto, "includes", Native::ArrayIncludes)?;
    b.method(array_proto, "at", Native::ArrayAt)?;
    b.method(array_proto, "concat", Native::ArrayConcat)?;
    b.method(array_proto, "slice", Native::ArraySlice)?;
    b.method(array_proto, "lastIndexOf", Native::ArrayLastIndexOf)?;
    b.method(array_proto, "find", Native::ArrayFind)?;
    b.method(array_proto, "findIndex", Native::ArrayFindIndex)?;
    b.method(array_proto, "findLast", Native::ArrayFindLast)?;
    b.method(array_proto, "findLastIndex", Native::ArrayFindLastIndex)?;
    b.method(array_proto, "forEach", Native::ArrayForEach)?;
    b.method(array_proto, "map", Native::ArrayMap)?;
    b.method(array_proto, "filter", Native::ArrayFilter)?;
    b.method(array_proto, "some", Native::ArraySome)?;
    b.method(array_proto, "every", Native::ArrayEvery)?;
    b.method(array_proto, "reduce", Native::ArrayReduce)?;
    b.method(array_proto, "reduceRight", Native::ArrayReduceRight)?;
    b.method(array_proto, "shift", Native::ArrayShift)?;
    b.method(array_proto, "unshift", Native::ArrayUnshift)?;
    b.method(array_proto, "reverse", Native::ArrayReverse)?;
    b.method(array_proto, "splice", Native::ArraySplice)?;
    b.method(array_proto, "sort", Native::ArraySort)?;
    b.method(array_proto, "copyWithin", Native::ArrayCopyWithin)?;
    b.method(array_proto, "flat", Native::ArrayFlat)?;
    b.method(array_proto, "flatMap", Native::ArrayFlatMap)?;
    b.method(array_proto, "toSorted", Native::ArrayToSorted)?;
    b.method(array_proto, "toReversed", Native::ArrayToReversed)?;
    b.method(array_proto, "toSpliced", Native::ArrayToSpliced)?;
    b.method(array_proto, "with", Native::ArrayWith)?;
    b.method(array_proto, "fill", Native::ArrayFill)?;
    b.method(array_ctor, "of", Native::ArrayOf)?;
    b.method(array_ctor, "fromAsync", Native::ArrayFromAsync)?;
    // Array.prototype.toString looks up the current `join` method on each call.
    let array_to_string = b.function(array_proto, "toString", Native::ArrayToString)?;

    let mut error_ctor: Option<ObjRef> = None;
    for (name, id, proto) in [
        ("Error", Native::ErrorCtor, error_proto),
        ("TypeError", Native::TypeErrorCtor, type_error_proto),
        ("RangeError", Native::RangeErrorCtor, range_error_proto),
        (
            "ReferenceError",
            Native::ReferenceErrorCtor,
            reference_error_proto,
        ),
        ("SyntaxError", Native::SyntaxErrorCtor, syntax_error_proto),
        ("EvalError", Native::EvalErrorCtor, eval_error_proto),
        ("URIError", Native::URIErrorCtor, uri_error_proto),
        (
            "AggregateError",
            Native::AggregateErrorCtor,
            aggregate_error_proto,
        ),
        (
            "SuppressedError",
            Native::SuppressedErrorCtor,
            suppressed_error_proto,
        ),
    ] {
        let constructor = b.constructor(global, name, id, proto)?;
        // Each native error constructor inherits from %Error%, which is registered first.
        match error_ctor {
            Some(base) => b
                .heap
                .object_mut(constructor)?
                .set_proto(Value::object(base)),
            None => error_ctor = Some(constructor),
        }
        let text = b.string(name)?;
        let empty = b.string("")?;
        b.heap
            .add_property_with(proto, names::NAME, text, ATTR_WRITABLE | ATTR_CONFIGURABLE)?;
        b.heap.add_property_with(
            proto,
            names::MESSAGE,
            empty,
            ATTR_WRITABLE | ATTR_CONFIGURABLE,
        )?;
    }
    if let Some(base) = error_ctor {
        b.method(base, "isError", Native::ErrorIsError)?;
        b.method(base, "captureStackTrace", Native::ErrorCaptureStackTrace)?;
        b.accessor(
            base,
            "stackTraceLimit",
            Native::ErrorLimitGet,
            Some(Native::ErrorLimitSet),
        )?;
        b.accessor(
            base,
            "prepareStackTrace",
            Native::ErrorPrepareGet,
            Some(Native::ErrorPrepareSet),
        )?;
    }
    b.method(error_proto, "toString", Native::ErrorToString)?;
    b.accessor(
        error_proto,
        "stack",
        Native::ErrorStackGet,
        Some(Native::ErrorStackSet),
    )?;

    // Map, Set, WeakMap and WeakSet, with the iterators of Map and Set.
    let map_proto = b.object(object_proto)?;
    let map_ctor = b.constructor(global, "Map", Native::MapCtor, map_proto)?;
    b.accessor_under(
        map_ctor,
        names::SPECIES,
        "[Symbol.species]",
        Native::ArrayGetSpecies,
        None,
    )?;
    b.method(map_ctor, "groupBy", Native::MapGroupBy)?;
    b.method(map_proto, "get", Native::MapGet)?;
    b.method(map_proto, "set", Native::MapSet)?;
    b.method(map_proto, "getOrInsert", Native::MapGetOrInsert)?;
    b.method(
        map_proto,
        "getOrInsertComputed",
        Native::MapGetOrInsertComputed,
    )?;
    b.method(map_proto, "has", Native::MapHas)?;
    b.method(map_proto, "delete", Native::MapDelete)?;
    b.method(map_proto, "clear", Native::MapClear)?;
    b.method(map_proto, "forEach", Native::MapForEach)?;
    b.method(map_proto, "keys", Native::MapKeys)?;
    b.method(map_proto, "values", Native::MapValues)?;
    let map_entries = b.function(map_proto, "entries", Native::MapEntries)?;
    b.heap.add_property_with(
        map_proto,
        names::ITERATOR,
        Value::object(map_entries),
        ATTR_WRITABLE | ATTR_CONFIGURABLE,
    )?;
    b.getter(map_proto, "size", Native::MapSize)?;
    let tag = b.string("Map")?;
    b.heap
        .add_property_with(map_proto, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;
    let set_proto = b.object(object_proto)?;
    let set_ctor = b.constructor(global, "Set", Native::SetCtor, set_proto)?;
    b.accessor_under(
        set_ctor,
        names::SPECIES,
        "[Symbol.species]",
        Native::ArrayGetSpecies,
        None,
    )?;
    b.method(set_proto, "add", Native::SetAdd)?;
    b.method(set_proto, "has", Native::SetHas)?;
    b.method(set_proto, "delete", Native::SetDelete)?;
    b.method(set_proto, "union", Native::SetPrototypeUnion)?;
    b.method(set_proto, "intersection", Native::SetPrototypeIntersection)?;
    b.method(set_proto, "difference", Native::SetPrototypeDifference)?;
    b.method(
        set_proto,
        "symmetricDifference",
        Native::SetPrototypeSymmetricDifference,
    )?;
    b.method(set_proto, "isSubsetOf", Native::SetPrototypeIsSubsetOf)?;
    b.method(set_proto, "isSupersetOf", Native::SetPrototypeIsSupersetOf)?;
    b.method(
        set_proto,
        "isDisjointFrom",
        Native::SetPrototypeIsDisjointFrom,
    )?;
    b.method(set_proto, "clear", Native::SetClear)?;
    b.method(set_proto, "forEach", Native::SetForEach)?;
    let set_values = b.function(set_proto, "values", Native::SetValues)?;
    let keys_name = b.heap.intern_str("keys")?;
    b.heap.add_property_with(
        set_proto,
        keys_name,
        Value::object(set_values),
        ATTR_WRITABLE | ATTR_CONFIGURABLE,
    )?;
    b.heap.add_property_with(
        set_proto,
        names::ITERATOR,
        Value::object(set_values),
        ATTR_WRITABLE | ATTR_CONFIGURABLE,
    )?;
    b.method(set_proto, "entries", Native::SetEntries)?;
    b.getter(set_proto, "size", Native::SetSize)?;
    let tag = b.string("Set")?;
    b.heap
        .add_property_with(set_proto, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;
    let weak_map_proto = b.object(object_proto)?;
    b.constructor(global, "WeakMap", Native::WeakMapCtor, weak_map_proto)?;
    b.method(weak_map_proto, "get", Native::WeakMapGet)?;
    b.method(weak_map_proto, "set", Native::WeakMapSet)?;
    b.method(weak_map_proto, "has", Native::WeakMapHas)?;
    b.method(weak_map_proto, "delete", Native::WeakMapDelete)?;
    b.method(weak_map_proto, "getOrInsert", Native::WeakMapGetOrInsert)?;
    b.method(
        weak_map_proto,
        "getOrInsertComputed",
        Native::WeakMapGetOrInsertComputed,
    )?;
    let tag = b.string("WeakMap")?;
    b.heap
        .add_property_with(weak_map_proto, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;
    let weak_set_proto = b.object(object_proto)?;
    b.constructor(global, "WeakSet", Native::WeakSetCtor, weak_set_proto)?;
    b.method(weak_set_proto, "add", Native::WeakSetAdd)?;
    b.method(weak_set_proto, "has", Native::WeakSetHas)?;
    b.method(weak_set_proto, "delete", Native::WeakSetDelete)?;
    let tag = b.string("WeakSet")?;
    b.heap
        .add_property_with(weak_set_proto, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;
    let weak_ref_proto = b.object(object_proto)?;
    b.constructor(global, "WeakRef", Native::WeakRefCtor, weak_ref_proto)?;
    b.method(weak_ref_proto, "deref", Native::WeakRefDeref)?;
    let tag = b.string("WeakRef")?;
    b.heap
        .add_property_with(weak_ref_proto, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;
    let shadow_realm_proto = b.object(object_proto)?;
    b.constructor(
        global,
        "ShadowRealm",
        Native::ShadowRealmCtor,
        shadow_realm_proto,
    )?;
    b.method(shadow_realm_proto, "evaluate", Native::ShadowRealmEvaluate)?;
    b.method(
        shadow_realm_proto,
        "importValue",
        Native::ShadowRealmImportValue,
    )?;
    let tag = b.string("ShadowRealm")?;
    b.heap.add_property_with(
        shadow_realm_proto,
        names::TO_STRING_TAG,
        tag,
        ATTR_CONFIGURABLE,
    )?;
    let finalization_registry_proto = b.object(object_proto)?;
    b.constructor(
        global,
        "FinalizationRegistry",
        Native::FinalizationRegistryCtor,
        finalization_registry_proto,
    )?;
    b.method(
        finalization_registry_proto,
        "register",
        Native::FinalizationRegistryRegister,
    )?;
    b.method(
        finalization_registry_proto,
        "unregister",
        Native::FinalizationRegistryUnregister,
    )?;
    let tag = b.string("FinalizationRegistry")?;
    b.heap.add_property_with(
        finalization_registry_proto,
        names::TO_STRING_TAG,
        tag,
        ATTR_CONFIGURABLE,
    )?;
    let shared_array_buffer_proto = b.object(object_proto)?;
    let shared_array_buffer_ctor = b.constructor(
        global,
        "SharedArrayBuffer",
        Native::SharedArrayBufferCtor,
        shared_array_buffer_proto,
    )?;
    b.accessor_under(
        shared_array_buffer_ctor,
        names::SPECIES,
        "[Symbol.species]",
        Native::ArrayBufferSpecies,
        None,
    )?;
    b.getter(
        shared_array_buffer_proto,
        "byteLength",
        Native::SharedArrayBufferByteLength,
    )?;
    b.getter(
        shared_array_buffer_proto,
        "growable",
        Native::SharedArrayBufferGrowable,
    )?;
    b.getter(
        shared_array_buffer_proto,
        "maxByteLength",
        Native::SharedArrayBufferMaxByteLength,
    )?;
    b.method(
        shared_array_buffer_proto,
        "grow",
        Native::SharedArrayBufferGrow,
    )?;
    b.method(
        shared_array_buffer_proto,
        "slice",
        Native::SharedArrayBufferSlice,
    )?;
    let tag = b.string("SharedArrayBuffer")?;
    b.heap.add_property_with(
        shared_array_buffer_proto,
        names::TO_STRING_TAG,
        tag,
        ATTR_CONFIGURABLE,
    )?;
    let data_view_proto = b.object(object_proto)?;
    b.constructor(global, "DataView", Native::DataViewCtor, data_view_proto)?;
    b.getter(data_view_proto, "buffer", Native::DataViewBuffer)?;
    b.getter(data_view_proto, "byteLength", Native::DataViewByteLength)?;
    b.getter(data_view_proto, "byteOffset", Native::DataViewByteOffset)?;
    b.method(data_view_proto, "getInt8", Native::DataViewGetInt8)?;
    b.method(data_view_proto, "getUint8", Native::DataViewGetUint8)?;
    b.method(data_view_proto, "getInt16", Native::DataViewGetInt16)?;
    b.method(data_view_proto, "getUint16", Native::DataViewGetUint16)?;
    b.method(data_view_proto, "getInt32", Native::DataViewGetInt32)?;
    b.method(data_view_proto, "getUint32", Native::DataViewGetUint32)?;
    b.method(data_view_proto, "getFloat16", Native::DataViewGetFloat16)?;
    b.method(data_view_proto, "getFloat32", Native::DataViewGetFloat32)?;
    b.method(data_view_proto, "getFloat64", Native::DataViewGetFloat64)?;
    b.method(data_view_proto, "getBigInt64", Native::DataViewGetBigInt64)?;
    b.method(
        data_view_proto,
        "getBigUint64",
        Native::DataViewGetBigUint64,
    )?;
    b.method(data_view_proto, "setInt8", Native::DataViewSetInt8)?;
    b.method(data_view_proto, "setUint8", Native::DataViewSetUint8)?;
    b.method(data_view_proto, "setInt16", Native::DataViewSetInt16)?;
    b.method(data_view_proto, "setUint16", Native::DataViewSetUint16)?;
    b.method(data_view_proto, "setInt32", Native::DataViewSetInt32)?;
    b.method(data_view_proto, "setUint32", Native::DataViewSetUint32)?;
    b.method(data_view_proto, "setFloat16", Native::DataViewSetFloat16)?;
    b.method(data_view_proto, "setFloat32", Native::DataViewSetFloat32)?;
    b.method(data_view_proto, "setFloat64", Native::DataViewSetFloat64)?;
    b.method(data_view_proto, "setBigInt64", Native::DataViewSetBigInt64)?;
    b.method(
        data_view_proto,
        "setBigUint64",
        Native::DataViewSetBigUint64,
    )?;
    let tag = b.string("DataView")?;
    b.heap.add_property_with(
        data_view_proto,
        names::TO_STRING_TAG,
        tag,
        ATTR_CONFIGURABLE,
    )?;
    let map_iterator_proto = b.object(iterator_proto)?;
    b.method(map_iterator_proto, "next", Native::MapIteratorNext)?;
    let tag = b.string("Map Iterator")?;
    b.heap.add_property_with(
        map_iterator_proto,
        names::TO_STRING_TAG,
        tag,
        ATTR_CONFIGURABLE,
    )?;
    let set_iterator_proto = b.object(iterator_proto)?;
    b.method(set_iterator_proto, "next", Native::SetIteratorNext)?;
    let tag = b.string("Set Iterator")?;
    b.heap.add_property_with(
        set_iterator_proto,
        names::TO_STRING_TAG,
        tag,
        ATTR_CONFIGURABLE,
    )?;

    let bigint_proto = b.object(object_proto)?;
    let bigint_ctor = b.constructor(global, "BigInt", Native::BigIntCtor, bigint_proto)?;
    b.method(bigint_ctor, "asIntN", Native::BigIntAsIntN)?;
    b.method(bigint_ctor, "asUintN", Native::BigIntAsUintN)?;
    b.method(bigint_proto, "toLocaleString", Native::BigIntToLocaleString)?;
    b.method(bigint_proto, "toString", Native::BigIntToString)?;
    b.method(bigint_proto, "valueOf", Native::BigIntValueOf)?;
    let tag = b.string("BigInt")?;
    b.heap
        .add_property_with(bigint_proto, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;

    // ArrayBuffer and the typed arrays, whose element prototypes inherit from %TypedArray%.
    let array_buffer_proto = b.object(object_proto)?;
    let array_buffer_ctor = b.constructor(
        global,
        "ArrayBuffer",
        Native::ArrayBufferCtor,
        array_buffer_proto,
    )?;
    b.method(array_buffer_ctor, "isView", Native::ArrayBufferIsView)?;
    b.accessor_under(
        array_buffer_ctor,
        names::SPECIES,
        "[Symbol.species]",
        Native::ArrayBufferSpecies,
        None,
    )?;
    b.getter(
        array_buffer_proto,
        "byteLength",
        Native::ArrayBufferByteLength,
    )?;
    b.getter(
        array_buffer_proto,
        "maxByteLength",
        Native::ArrayBufferMaxByteLength,
    )?;
    b.getter(
        array_buffer_proto,
        "resizable",
        Native::ArrayBufferResizable,
    )?;
    b.getter(array_buffer_proto, "detached", Native::ArrayBufferDetached)?;
    b.getter(
        array_buffer_proto,
        "immutable",
        Native::ArrayBufferImmutable,
    )?;
    let tag = b.string("ArrayBuffer")?;
    b.heap.add_property_with(
        array_buffer_proto,
        names::TO_STRING_TAG,
        tag,
        ATTR_CONFIGURABLE,
    )?;
    let typed_array_proto = b.object(object_proto)?;
    let typed_array_ctor = b.native(Native::TypedArrayAbstractCtor)?;
    b.function_properties(typed_array_ctor, "TypedArray", 0)?;
    b.heap.add_property_with(
        typed_array_ctor,
        names::PROTOTYPE,
        Value::object(typed_array_proto),
        0,
    )?;
    b.heap.add_property_with(
        typed_array_proto,
        names::CONSTRUCTOR,
        Value::object(typed_array_ctor),
        ATTR_WRITABLE | ATTR_CONFIGURABLE,
    )?;
    b.accessor_under(
        typed_array_ctor,
        names::SPECIES,
        "[Symbol.species]",
        Native::TypedArraySpecies,
        None,
    )?;
    b.getter(typed_array_proto, "buffer", Native::TypedArrayBuffer)?;
    b.getter(
        typed_array_proto,
        "byteLength",
        Native::TypedArrayByteLength,
    )?;
    b.getter(
        typed_array_proto,
        "byteOffset",
        Native::TypedArrayByteOffset,
    )?;
    b.getter(typed_array_proto, "length", Native::TypedArrayLength)?;
    b.accessor_under(
        typed_array_proto,
        names::TO_STRING_TAG,
        "[Symbol.toStringTag]",
        Native::TypedArrayToStringTag,
        None,
    )?;
    b.method(typed_array_proto, "at", Native::TypedArrayAt)?;
    b.method(
        typed_array_proto,
        "copyWithin",
        Native::TypedArrayCopyWithin,
    )?;
    b.method(typed_array_proto, "every", Native::TypedArrayEvery)?;
    b.method(typed_array_proto, "fill", Native::TypedArrayFill)?;
    b.method(typed_array_proto, "filter", Native::TypedArrayFilter)?;
    b.method(typed_array_proto, "find", Native::TypedArrayFind)?;
    b.method(typed_array_proto, "findIndex", Native::TypedArrayFindIndex)?;
    b.method(typed_array_proto, "findLast", Native::TypedArrayFindLast)?;
    b.method(
        typed_array_proto,
        "findLastIndex",
        Native::TypedArrayFindLastIndex,
    )?;
    b.method(typed_array_proto, "forEach", Native::TypedArrayForEach)?;
    b.method(typed_array_proto, "includes", Native::TypedArrayIncludes)?;
    b.method(typed_array_proto, "indexOf", Native::TypedArrayIndexOf)?;
    b.method(typed_array_proto, "join", Native::TypedArrayJoin)?;
    b.method(
        typed_array_proto,
        "lastIndexOf",
        Native::TypedArrayLastIndexOf,
    )?;
    b.method(typed_array_proto, "map", Native::TypedArrayMap)?;
    b.method(typed_array_proto, "reduce", Native::TypedArrayReduce)?;
    b.method(
        typed_array_proto,
        "reduceRight",
        Native::TypedArrayReduceRight,
    )?;
    b.method(typed_array_proto, "reverse", Native::TypedArrayReverse)?;
    b.method(typed_array_proto, "set", Native::TypedArraySet)?;
    b.method(typed_array_proto, "slice", Native::TypedArraySlice)?;
    b.method(typed_array_proto, "some", Native::TypedArraySome)?;
    b.method(typed_array_proto, "sort", Native::TypedArraySort)?;
    b.method(typed_array_proto, "subarray", Native::TypedArraySubarray)?;
    b.method(
        typed_array_proto,
        "toLocaleString",
        Native::TypedArrayToLocaleString,
    )?;
    b.method(
        typed_array_proto,
        "toReversed",
        Native::TypedArrayToReversed,
    )?;
    b.method(typed_array_proto, "toSorted", Native::TypedArrayToSorted)?;
    b.method(typed_array_proto, "with", Native::TypedArrayWith)?;
    let typed_values = b.function(typed_array_proto, "values", Native::TypedArrayValues)?;
    b.heap.add_property_with(
        typed_array_proto,
        names::ITERATOR,
        Value::object(typed_values),
        ATTR_WRITABLE | ATTR_CONFIGURABLE,
    )?;
    let typed_keys = b.function(typed_array_proto, "keys", Native::TypedArrayKeys)?;
    let typed_entries = b.function(typed_array_proto, "entries", Native::TypedArrayEntries)?;
    let _ = (typed_keys, typed_entries);
    b.heap.add_property_with(
        typed_array_proto,
        names::TO_STRING,
        Value::object(array_to_string),
        ATTR_WRITABLE | ATTR_CONFIGURABLE,
    )?;
    b.method(typed_array_ctor, "from", Native::TypedArrayFrom)?;
    b.method(typed_array_ctor, "of", Native::TypedArrayOf)?;
    b.method(array_buffer_proto, "slice", Native::ArrayBufferSlice)?;
    b.method(array_buffer_proto, "resize", Native::ArrayBufferResize)?;
    b.method(array_buffer_proto, "transfer", Native::ArrayBufferTransfer)?;
    b.method(
        array_buffer_proto,
        "transferToFixedLength",
        Native::ArrayBufferTransferToFixedLength,
    )?;
    b.method(
        array_buffer_proto,
        "transferToImmutable",
        Native::ArrayBufferTransferToImmutable,
    )?;
    b.method(
        array_buffer_proto,
        "sliceToImmutable",
        Native::ArrayBufferSliceToImmutable,
    )?;
    let bytes_name = b.heap.intern_str("BYTES_PER_ELEMENT")?;
    let mut typed_protos = [object_proto; 12];
    let mut typed_ctors = [object_proto; 12];
    let concrete = [
        (
            "Int8Array",
            Native::Int8ArrayCtor,
            crate::typed_array::Element::Int8,
        ),
        (
            "Uint8Array",
            Native::Uint8ArrayCtor,
            crate::typed_array::Element::Uint8,
        ),
        (
            "Uint8ClampedArray",
            Native::Uint8ClampedArrayCtor,
            crate::typed_array::Element::Uint8Clamped,
        ),
        (
            "Int16Array",
            Native::Int16ArrayCtor,
            crate::typed_array::Element::Int16,
        ),
        (
            "Uint16Array",
            Native::Uint16ArrayCtor,
            crate::typed_array::Element::Uint16,
        ),
        (
            "Int32Array",
            Native::Int32ArrayCtor,
            crate::typed_array::Element::Int32,
        ),
        (
            "Uint32Array",
            Native::Uint32ArrayCtor,
            crate::typed_array::Element::Uint32,
        ),
        (
            "Float16Array",
            Native::Float16ArrayCtor,
            crate::typed_array::Element::Float16,
        ),
        (
            "Float32Array",
            Native::Float32ArrayCtor,
            crate::typed_array::Element::Float32,
        ),
        (
            "Float64Array",
            Native::Float64ArrayCtor,
            crate::typed_array::Element::Float64,
        ),
        (
            "BigInt64Array",
            Native::BigInt64ArrayCtor,
            crate::typed_array::Element::BigInt64,
        ),
        (
            "BigUint64Array",
            Native::BigUint64ArrayCtor,
            crate::typed_array::Element::BigUint64,
        ),
    ];
    for (name, native, element) in concrete {
        let proto = b.object(typed_array_proto)?;
        let ctor = b.constructor(global, name, native, proto)?;
        b.heap
            .object_mut(ctor)?
            .set_proto(Value::object(typed_array_ctor));
        let size = Value::number(element.size() as f64);
        b.heap.add_property_with(ctor, bytes_name, size, 0)?;
        b.heap.add_property_with(proto, bytes_name, size, 0)?;
        if element == crate::typed_array::Element::Uint8 {
            b.method(ctor, "fromBase64", Native::Uint8ArrayFromBase64)?;
            b.method(ctor, "fromHex", Native::Uint8ArrayFromHex)?;
            b.method(proto, "toBase64", Native::Uint8ArrayToBase64)?;
            b.method(proto, "toHex", Native::Uint8ArrayToHex)?;
            b.method(proto, "setFromBase64", Native::Uint8ArraySetFromBase64)?;
            b.method(proto, "setFromHex", Native::Uint8ArraySetFromHex)?;
        }
        typed_protos[usize::from(element.index())] = proto;
        typed_ctors[usize::from(element.index())] = ctor;
    }

    let string_ctor = b.constructor(global, "String", Native::StringCtor, string_proto)?;
    b.method(string_ctor, "fromCharCode", Native::StringFromCharCode)?;
    b.method(string_ctor, "fromCodePoint", Native::StringFromCodePoint)?;
    b.method(string_ctor, "raw", Native::StringRaw)?;
    b.method(string_proto, "charCodeAt", Native::StringCharCodeAt)?;
    b.method(string_proto, "normalize", Native::StringNormalize)?;
    b.method(string_proto, "indexOf", Native::StringIndexOf)?;
    b.method(string_proto, "slice", Native::StringSlice)?;
    b.method(string_proto, "includes", Native::StringIncludes)?;
    b.method(string_proto, "charAt", Native::StringCharAt)?;
    b.method(string_proto, "concat", Native::StringConcat)?;
    b.method(string_proto, "lastIndexOf", Native::StringLastIndexOf)?;
    b.method(string_proto, "substring", Native::StringSubstring)?;
    b.method(string_proto, "substr", Native::StringSubstr)?;
    b.method(string_proto, "toString", Native::StringToString)?;
    b.method(string_proto, "valueOf", Native::StringToString)?;
    b.method(string_proto, "trim", Native::StringTrim)?;
    let trim_start = b.function(string_proto, "trimStart", Native::StringTrimStart)?;
    let trim_end = b.function(string_proto, "trimEnd", Native::StringTrimEnd)?;
    // Annex B.2.2: the legacy names are the same function objects (B.2.2.15, B.2.2.16).
    b.define(string_proto, "trimLeft", Value::object(trim_start))?;
    b.define(string_proto, "trimRight", Value::object(trim_end))?;
    for (name, id) in [
        ("anchor", Native::StringAnchor),
        ("big", Native::StringBig),
        ("blink", Native::StringBlink),
        ("bold", Native::StringBold),
        ("fixed", Native::StringFixed),
        ("fontcolor", Native::StringFontcolor),
        ("fontsize", Native::StringFontsize),
        ("italics", Native::StringItalics),
        ("link", Native::StringLink),
        ("small", Native::StringSmall),
        ("strike", Native::StringStrike),
        ("sub", Native::StringSub),
        ("sup", Native::StringSup),
    ] {
        b.method(string_proto, name, id)?;
    }
    b.method(string_proto, "padStart", Native::StringPadStart)?;
    b.method(string_proto, "padEnd", Native::StringPadEnd)?;
    b.method(string_proto, "toLowerCase", Native::StringToLowerCase)?;
    b.method(string_proto, "matchAll", Native::StringMatchAll)?;
    b.symbol_method(
        string_proto,
        names::ITERATOR,
        "[Symbol.iterator]",
        Native::StringIterator,
    )?;
    let string_iterator_proto = b.object(iterator_proto)?;
    b.method(string_iterator_proto, "next", Native::StringIteratorNext)?;
    let tag = b.string("String Iterator")?;
    b.heap.add_property_with(
        string_iterator_proto,
        names::TO_STRING_TAG,
        tag,
        ATTR_CONFIGURABLE,
    )?;
    b.symbol_method(
        string_iterator_proto,
        names::ITERATOR,
        "[Symbol.iterator]",
        Native::IteratorSelf,
    )?;
    b.method(
        string_proto,
        "toLocaleLowerCase",
        Native::StringToLocaleLowerCase,
    )?;
    b.method(string_proto, "toUpperCase", Native::StringToUpperCase)?;
    b.method(
        string_proto,
        "toLocaleUpperCase",
        Native::StringToLocaleUpperCase,
    )?;
    b.method(string_proto, "localeCompare", Native::StringLocaleCompare)?;
    b.method(string_proto, "isWellFormed", Native::StringIsWellFormed)?;
    b.method(string_proto, "toWellFormed", Native::StringToWellFormed)?;
    b.method(string_proto, "startsWith", Native::StringStartsWith)?;
    b.method(string_proto, "endsWith", Native::StringEndsWith)?;
    b.method(string_proto, "repeat", Native::StringRepeat)?;
    b.method(string_proto, "codePointAt", Native::StringCodePointAt)?;
    b.method(string_proto, "at", Native::StringAt)?;
    let number_ctor = b.constructor(global, "Number", Native::NumberCtor, number_proto)?;
    b.constant(number_ctor, "NaN", Value::number(f64::NAN))?;
    b.constant(
        number_ctor,
        "POSITIVE_INFINITY",
        Value::number(f64::INFINITY),
    )?;
    b.constant(
        number_ctor,
        "NEGATIVE_INFINITY",
        Value::number(f64::NEG_INFINITY),
    )?;
    b.constant(number_ctor, "MAX_VALUE", Value::number(f64::MAX))?;
    // The smallest positive subnormal value.
    b.constant(number_ctor, "MIN_VALUE", Value::number(f64::from_bits(1)))?;
    b.constant(number_ctor, "EPSILON", Value::number(f64::EPSILON))?;
    b.method(number_proto, "valueOf", Native::NumberValueOf)?;
    b.method(number_proto, "toString", Native::NumberToString)?;
    b.method(number_proto, "toLocaleString", Native::NumberToLocaleString)?;
    b.method(number_proto, "toExponential", Native::NumberToExponential)?;
    b.method(number_proto, "toPrecision", Native::NumberToPrecision)?;
    b.method(number_proto, "toFixed", Native::NumberToFixed)?;
    for (name, id) in [
        ("isFinite", Native::NumberIsFinite),
        ("isNaN", Native::NumberIsNaN),
        ("isInteger", Native::NumberIsInteger),
        ("isSafeInteger", Native::NumberIsSafeInteger),
    ] {
        b.method(number_ctor, name, id)?;
    }
    b.constant(
        number_ctor,
        "MAX_SAFE_INTEGER",
        Value::number(9_007_199_254_740_991.0),
    )?;
    b.constant(
        number_ctor,
        "MIN_SAFE_INTEGER",
        Value::number(-9_007_199_254_740_991.0),
    )?;
    b.method(global, "isFinite", Native::GlobalIsFinite)?;
    b.method(global, "isNaN", Native::GlobalIsNaN)?;
    b.method(global, "encodeURI", Native::GlobalEncodeUri)?;
    b.method(
        global,
        "encodeURIComponent",
        Native::GlobalEncodeUriComponent,
    )?;
    b.method(global, "decodeURI", Native::GlobalDecodeUri)?;
    b.method(global, "escape", Native::GlobalEscape)?;
    b.method(global, "unescape", Native::GlobalUnescape)?;
    b.method(
        global,
        "decodeURIComponent",
        Native::GlobalDecodeUriComponent,
    )?;
    b.constant(global, "NaN", Value::number(f64::NAN))?;
    b.constant(global, "Infinity", Value::number(f64::INFINITY))?;
    b.constant(global, "undefined", Value::UNDEFINED)?;
    b.method(global, "eval", Native::GlobalEval)?;
    let parse_int = b.function(global, "parseInt", Native::GlobalParseInt)?;
    let parse_float = b.function(global, "parseFloat", Native::GlobalParseFloat)?;
    b.define(number_ctor, "parseInt", Value::object(parse_int))?;
    b.define(number_ctor, "parseFloat", Value::object(parse_float))?;
    b.constructor(global, "Boolean", Native::BooleanCtor, boolean_proto)?;
    b.method(boolean_proto, "toString", Native::BooleanToString)?;
    b.method(boolean_proto, "valueOf", Native::BooleanValueOf)?;

    let math = b.object(object_proto)?;
    b.define(global, "Math", Value::object(math))?;
    for (name, id) in [
        ("floor", Native::MathFloor),
        ("ceil", Native::MathCeil),
        ("abs", Native::MathAbs),
        ("sqrt", Native::MathSqrt),
        ("max", Native::MathMax),
        ("min", Native::MathMin),
        ("round", Native::MathRound),
        ("pow", Native::MathPow),
        ("trunc", Native::MathTrunc),
        ("sign", Native::MathSign),
        ("log", Native::MathLog),
        ("exp", Native::MathExp),
        ("acos", Native::MathAcos),
        ("acosh", Native::MathAcosh),
        ("asin", Native::MathAsin),
        ("asinh", Native::MathAsinh),
        ("atan", Native::MathAtan),
        ("atanh", Native::MathAtanh),
        ("atan2", Native::MathAtan2),
        ("cbrt", Native::MathCbrt),
        ("cos", Native::MathCos),
        ("cosh", Native::MathCosh),
        ("expm1", Native::MathExpm1),
        ("log1p", Native::MathLog1p),
        ("log2", Native::MathLog2),
        ("log10", Native::MathLog10),
        ("sin", Native::MathSin),
        ("sinh", Native::MathSinh),
        ("tan", Native::MathTan),
        ("tanh", Native::MathTanh),
        ("hypot", Native::MathHypot),
        ("fround", Native::MathFround),
        ("imul", Native::MathImul),
        ("clz32", Native::MathClz32),
        ("random", Native::MathRandom),
        ("f16round", Native::MathF16Round),
        ("sumPrecise", Native::MathSumPrecise),
    ] {
        b.method(math, name, id)?;
    }
    b.constant(math, "PI", Value::number(core::f64::consts::PI))?;
    b.constant(math, "E", Value::number(core::f64::consts::E))?;
    b.constant(math, "LN10", Value::number(core::f64::consts::LN_10))?;
    b.constant(math, "LN2", Value::number(core::f64::consts::LN_2))?;
    b.constant(math, "LOG10E", Value::number(core::f64::consts::LOG10_E))?;
    b.constant(math, "LOG2E", Value::number(core::f64::consts::LOG2_E))?;
    b.constant(
        math,
        "SQRT1_2",
        Value::number(core::f64::consts::FRAC_1_SQRT_2),
    )?;
    b.constant(math, "SQRT2", Value::number(core::f64::consts::SQRT_2))?;
    let tag = b.string("Math")?;
    b.heap
        .add_property_with(math, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;

    let atomics = b.object(object_proto)?;
    b.define(global, "Atomics", Value::object(atomics))?;
    for (name, id) in [
        ("add", Native::AtomicsAdd),
        ("and", Native::AtomicsAnd),
        ("compareExchange", Native::AtomicsCompareExchange),
        ("exchange", Native::AtomicsExchange),
        ("isLockFree", Native::AtomicsIsLockFree),
        ("load", Native::AtomicsLoad),
        ("or", Native::AtomicsOr),
        ("store", Native::AtomicsStore),
        ("sub", Native::AtomicsSub),
        ("wait", Native::AtomicsWait),
        ("waitAsync", Native::AtomicsWaitAsync),
        ("notify", Native::AtomicsNotify),
        ("xor", Native::AtomicsXor),
        ("pause", Native::AtomicsPause),
    ] {
        b.method(atomics, name, id)?;
    }
    let tag = b.string("Atomics")?;
    b.heap
        .add_property_with(atomics, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;

    // %AbstractModuleSource%, which hosts reach through Runtime::define_abstract_module_source.
    let abstract_module_source_proto = b.object(object_proto)?;
    let abstract_module_source = b.native(Native::AbstractModuleSourceCtor)?;
    b.function_properties(abstract_module_source, "AbstractModuleSource", 0)?;
    b.heap.add_property_with(
        abstract_module_source,
        names::PROTOTYPE,
        Value::object(abstract_module_source_proto),
        0,
    )?;
    b.heap.add_property_with(
        abstract_module_source_proto,
        names::CONSTRUCTOR,
        Value::object(abstract_module_source),
        ATTR_WRITABLE | ATTR_CONFIGURABLE,
    )?;
    b.accessor_under(
        abstract_module_source_proto,
        names::TO_STRING_TAG,
        "[Symbol.toStringTag]",
        Native::AbstractModuleSourceToStringTag,
        None,
    )?;

    let script_scope = b.heap.alloc_object(Value::NULL, Kind::Ordinary)?;
    Ok(Realm {
        handles_end: b.heap.objects_end(),
        global,
        object_proto,
        function_proto,
        throw_type_error: thrower,
        array_proto,
        array_values: values,
        string_proto,
        error_proto,
        type_error_proto,
        range_error_proto,
        reference_error_proto,
        syntax_error_proto,
        eval_error_proto,
        uri_error_proto,
        aggregate_error_proto,
        suppressed_error_proto,
        disposable_stack_proto,
        async_disposable_stack_proto,
        weak_ref_proto,
        shadow_realm_proto,
        temporal: object_proto,
        temporal_protos: [object_proto; crate::temporal::CLASS_COUNT],
        temporal_defined: false,
        intl: object_proto,
        intl_protos: [object_proto; crate::intl::PROTO_COUNT],
        intl_fallback: object_proto,
        intl_defined: false,
        finalization_registry_proto,
        shared_array_buffer_proto,
        data_view_proto,
        number_proto,
        boolean_proto,
        symbol_proto,
        regexp_proto,
        regexp_ctor,
        array_iterator_proto,
        date_proto,
        iterator_proto,
        generator_proto,
        promise_proto,
        job_queue,
        string_iterator_proto,
        regexp_string_iterator_proto,
        generator_function_proto,
        async_function_proto,
        async_generator_function_proto,
        async_generator_proto,
        async_iterator_proto,
        async_from_sync_proto,
        map_proto,
        set_proto,
        weak_map_proto,
        weak_set_proto,
        map_iterator_proto,
        set_iterator_proto,
        iterator_ctor,
        iterator_helper_proto,
        wrap_iterator_proto,
        bigint_proto,
        array_buffer_proto,
        array_buffer_ctor,
        shared_array_buffer_ctor,
        abstract_module_source_proto,
        abstract_module_source_ctor: abstract_module_source,
        typed_array_proto,
        typed_protos,
        typed_ctors,
        script_scope,
        regexp_statics: crate::regexp_builtins::RegExpStatics::INITIAL,
        stack_traces: crate::stack_trace::StackTraces::new(),
    })
}

/// Batches native loop work so the tick budget is charged once per `BATCH` units.
pub(crate) struct Work {
    pending: u64,
}

impl Work {
    const BATCH: u64 = 4096;

    pub(crate) const fn new() -> Self {
        Self { pending: 0 }
    }

    pub(crate) fn add(&mut self, vm: &mut Vm, units: usize) -> VmResult<()> {
        self.pending = self.pending.saturating_add(units as u64);
        if self.pending >= Self::BATCH {
            vm.charge_native_work(self.pending)?;
            self.pending = 0;
        }
        Ok(())
    }

    pub(crate) fn finish(self, vm: &mut Vm) -> VmResult<()> {
        vm.charge_native_work(self.pending)
    }
}

pub(crate) fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).copied().unwrap_or(Value::UNDEFINED)
}

/// A join result of N UTF-16 units needs at least N bytes of retained heap storage.
/// Check that necessary lower bound before growing the *unaccounted* temporary buffer,
/// and use fallible reservation so hostile separators cannot abort the process.
pub(crate) fn append_join_units(
    out: &mut TextBuilder,
    source: &JsStr,
    heap_limit: usize,
) -> VmResult<()> {
    let next_len = out
        .len()
        .checked_add(source.len())
        .ok_or(Exn::OUT_OF_MEMORY)?;
    if next_len > heap_limit {
        return Err(Exn::OUT_OF_MEMORY);
    }
    out.push(source).ok_or(Exn::OUT_OF_MEMORY)
}

/// Appends the text of a number as [`append_join_units`] does, and gives its length.
pub(crate) fn append_number(
    out: &mut TextBuilder,
    number: f64,
    heap_limit: usize,
) -> VmResult<usize> {
    let mut digits = [0; 20];
    let text;
    let bytes = match crate::string::as_exact_integer(number) {
        Some(integer) => crate::string::integer_digits(integer, &mut digits),
        None => {
            text = NumberText::of(number);
            text.as_bytes()
        }
    };
    if out.len().saturating_add(bytes.len()) > heap_limit {
        return Err(Exn::OUT_OF_MEMORY);
    }
    out.push_bytes(bytes).ok_or(Exn::OUT_OF_MEMORY)?;
    Ok(bytes.len())
}

fn object_to_string(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let builtin = if this.is_undefined() {
        "Undefined"
    } else if this.is_null() {
        "Null"
    } else if this.as_string().is_some() {
        "String"
    } else if this.as_number().is_some() {
        "Number"
    } else if this.as_bool().is_some() {
        "Boolean"
    } else if let Some(object) = this.as_object() {
        let kind = vm.heap.object(object)?.kind;
        match kind.wrapped_value() {
            Some(value) if value.as_string().is_some() => "String",
            Some(value) if value.as_number().is_some() => "Number",
            Some(value) if value.as_bool().is_some() => "Boolean",
            _ => match kind {
                Kind::Arguments { .. } => "Arguments",
                Kind::RegExp { .. } => "RegExp",
                Kind::Date => "Date",
                Kind::Error { .. } => "Error",
                _ if is_array_value(vm, this)? => "Array",
                _ if vm.is_callable(this) => "Function",
                _ => "Object",
            },
        }
    } else {
        "Object"
    };
    // A string Symbol.toStringTag replaces the builtin tag. Symbols reach Symbol.prototype here.
    if !this.is_nullish() {
        let tag = vm.get_by_key(this, Key::Atom(names::TO_STRING_TAG))?;
        if tag.as_string().is_some() {
            let text = vm.coerce_js_string(tag)?;
            let mut units: Vec<u16> = "[object ".encode_utf16().collect();
            text.push_units_to(&mut units);
            units.push(u16::from(b']'));
            return vm.units_value(&units);
        }
    }
    let text = format!("[object {builtin}]");
    vm.text_value(&text)
}

fn number_arg(vm: &mut Vm, args: &[Value], index: usize) -> VmResult<f64> {
    vm.coerce_number(arg(args, index))
}

/// ToIntegerOrInfinity of an argument, with NaN as zero.
fn integer_arg(vm: &mut Vm, args: &[Value], index: usize) -> VmResult<f64> {
    let value = number_arg(vm, args, index)?;
    Ok(crate::string::to_integer(value))
}

/// ToIntegerOrInfinity clamped to `[0, length]`.
fn clamp_integer(value: f64, length: usize) -> usize {
    let integer = crate::string::to_integer(value);
    integer.clamp(0.0, length as f64) as usize
}

/// ToLength: a non-negative integer no larger than 2^53 - 1.
fn to_length(value: f64) -> usize {
    let integer = crate::string::to_integer(value);
    integer.clamp(0.0, 9_007_199_254_740_991.0) as usize
}

/// The code units of a string, in a buffer that can fail to allocate.
fn units_of(string: &JsStr) -> VmResult<Vec<u16>> {
    let mut units = Vec::new();
    push_string_units(&mut units, string)?;
    Ok(units)
}

fn push_string_units(units: &mut Vec<u16>, string: &JsStr) -> VmResult<()> {
    units
        .try_reserve(string.len())
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    string.push_units_to(units);
    Ok(())
}

pub(crate) fn substring_value(
    vm: &mut Vm,
    text: StrRef,
    from: usize,
    to: usize,
) -> VmResult<Value> {
    if to <= from {
        return vm.intern_value("");
    }
    if from == 0 && to == vm.heap.string_len(text)? {
        return Ok(Value::string(text));
    }
    if to == from + 1 {
        let unit = vm.heap.unit_at(text, from)?;
        return vm.unit_string(unit.ok_or(Exn(&Failure::Internal("string index")))?);
    }
    Ok(Value::string(vm.heap.substring(text, from, to)?))
}

/// The first place at or after `from` where `needle` is in `text`, which are flat strings.
pub(crate) fn find_text(
    vm: &mut Vm,
    text: StrRef,
    needle: StrRef,
    from: usize,
) -> VmResult<Option<usize>> {
    let mut from = from;
    if vm.heap.string(needle)?.is_empty() {
        return Ok((from <= vm.heap.string(text)?.len()).then_some(from));
    }
    loop {
        let found =
            vm.heap
                .string(text)?
                .search(vm.heap.string(needle)?, from, Work::BATCH as usize);
        let (result, work) = match found {
            Search::Found(at, work) => (Some(Some(at)), work),
            Search::Missing(work) => (Some(None), work),
            Search::More(at, work) => {
                from = at;
                (None, work)
            }
        };
        vm.charge_native_work(work as u64)?;
        if let Some(result) = result {
            return Ok(result);
        }
    }
}

/// The flat string of `value`, which is converted to one.
pub(crate) fn flat_text(vm: &mut Vm, value: Value) -> VmResult<StrRef> {
    let text = vm
        .coerce_string_value(value)?
        .as_string()
        .ok_or(Exn(&Failure::Internal("string conversion")))?;
    vm.heap.flat(text)?;
    Ok(text)
}

/// WhiteSpace and LineTerminator, as String.prototype.trim removes them.
fn is_js_whitespace(unit: u16) -> bool {
    matches!(
        unit,
        0x0009..=0x000D
            | 0x0020
            | 0x00A0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
            | 0xFEFF
    )
}

/// The primitive a receiver holds: the value itself, or what a wrapper object wraps.
fn primitive_data(vm: &mut Vm, this: Value) -> VmResult<Value> {
    if let Some(object) = this.as_object() {
        if let Some(value) = vm.heap.object(object)?.kind.wrapped_value() {
            return Ok(value);
        }
    }
    Ok(this)
}

/// thisNumberValue: the number a receiver holds, or a TypeError for any other receiver.
fn this_number(vm: &mut Vm, this: Value) -> VmResult<f64> {
    match primitive_data(vm, this)?.as_number() {
        Some(number) => Ok(number),
        None => Err(vm.throw_error(
            ErrorKind::Type,
            "Number.prototype method requires that 'this' be a Number",
        )),
    }
}

/// Number.prototype.toFixed for a finite number of magnitude below 1e21. The exact binary value is
/// rounded half up, the tie rule ECMA-262 specifies, which Rust's own formatting does not use.
fn fixed_text(number: f64, digits: usize) -> NumberText {
    let magnitude = number.abs();
    let mut text = NumberText::new();
    if number < 0.0 {
        text.push(b"-");
    }
    if let Some(units) = near_units(magnitude, digits) {
        let mut buffer = [0; 20];
        let units = crate::string::integer_digits(units, &mut buffer);
        if digits == 0 {
            text.push(units);
            return text;
        }
        let (integer, fraction) = units.split_at(units.len().saturating_sub(digits));
        text.push(if integer.is_empty() { b"0" } else { integer });
        text.push(b".");
        text.push_zeros((digits - fraction.len()) as i32);
        text.push(fraction);
        return text;
    }
    // Half of a unit of the last digit is 5^-digits / 2^(digits + 1), and the number is an odd
    // multiple of it in a tie.
    if magnitude == 0.0 || lowest_bit(magnitude) != -(digits as i32) - 1 {
        let _ = write!(text, "{magnitude:.digits$}");
        return text;
    }
    // A tie has one more digit, so this expansion is exact.
    let mut exact = NumberText::new();
    let more = digits + 1;
    let _ = write!(exact, "{magnitude:.more$}");
    let mut units: Vec<u8> = exact.as_bytes().to_vec();
    let next = units.pop();
    if digits == 0 {
        units.pop();
    }
    if next.is_some_and(|next| next >= b'5') && carry_one(&mut units) {
        units.insert(0, b'1');
    }
    text.push(&units);
    text
}

/// `magnitude` times 10^`digits`, rounded to an integer, when a product of doubles is precise
/// enough to tell which one that is.
fn near_units(magnitude: f64, digits: usize) -> Option<i64> {
    // Doubles hold these powers.
    let scaled = magnitude * 10f64.powi(i32::try_from(digits).ok().filter(|&power| power <= 15)?);
    if scaled >= 1e15 {
        return None;
    }
    let below = scaled.floor();
    let above_half = scaled - below - 0.5;
    // The product is off by at most half a unit in its last place, which is less than this.
    (above_half.abs() > scaled * f64::EPSILON).then(|| below as i64 + i64::from(above_half > 0.0))
}

/// Adds one to the last digit of a decimal, and says whether a one has to go before it.
fn carry_one(digits: &mut [u8]) -> bool {
    for digit in digits.iter_mut().rev().filter(|digit| **digit != b'.') {
        if *digit != b'9' {
            *digit += 1;
            return false;
        }
        *digit = b'0';
    }
    true
}

/// The first `count` digits of a finite magnitude, rounded half up, and the decimal exponent of
/// the first of them.
fn significant_digits(magnitude: f64, count: usize) -> (Vec<u8>, i32) {
    if magnitude == 0.0 {
        return (vec![b'0'; count], 0);
    }
    let places = count - 1;
    let mut text = NumberText::new();
    let _ = write!(text, "{magnitude:.places$e}");
    let mut exponent = text.take_exponent();
    let mut digits = text.as_bytes().to_vec();
    // As in `fixed_text`, for the number of decimal places that the last digit is at. It is one
    // more if the rounding gave the number another digit. Places before the point make the
    // condition necessary, not sufficient.
    let last = places as i32 - exponent;
    if ![-last - 1, -last - 2].contains(&lowest_bit(magnitude)) {
        return (digits, exponent);
    }
    // At most 1074 fractional digits, so this expansion is exact.
    let exact = format!("{magnitude:.1074e}");
    let (mantissa, power) = exact.split_once('e').unwrap_or((&exact, "0"));
    exponent = power.parse().unwrap_or(0);
    digits.clear();
    digits.extend(mantissa.bytes().filter(|&byte| byte != b'.'));
    let up = digits.get(count).is_some_and(|&next| next >= b'5');
    digits.truncate(count);
    if up && carry_one(&mut digits) {
        digits.insert(0, b'1');
        digits.pop();
        exponent += 1;
    }
    (digits, exponent)
}

/// The shortest digits that round-trip `magnitude`, and the exponent of the first digit.
fn shortest_digits(magnitude: f64) -> (Vec<u8>, i32) {
    if magnitude == 0.0 {
        return (vec![b'0'], 0);
    }
    let text = format!("{magnitude:e}");
    let (mantissa, exponent) = text.split_once('e').unwrap_or((text.as_str(), "0"));
    let digits: Vec<u8> = mantissa.bytes().filter(|&byte| byte != b'.').collect();
    (digits, exponent.parse().unwrap_or(0))
}

/// The exponential form `d.ddde+x` of `digits`, whose first digit has `exponent`.
fn exponential_string(digits: &[u8], exponent: i32) -> String {
    let mut text = String::new();
    text.push(char::from(digits[0]));
    if digits.len() > 1 {
        text.push('.');
        text.extend(digits[1..].iter().map(|&digit| char::from(digit)));
    }
    text.push('e');
    text.push(if exponent < 0 { '-' } else { '+' });
    text.push_str(&exponent.unsigned_abs().to_string());
    text
}

/// The `toPrecision` form of `digits`: fixed notation when the exponent is in range, and the
/// exponential form otherwise.
fn precision_string(digits: &[u8], exponent: i32) -> String {
    let count = digits.len() as i32;
    if exponent < -6 || exponent >= count {
        return exponential_string(digits, exponent);
    }
    let text: String = digits.iter().map(|&digit| char::from(digit)).collect();
    if exponent == count - 1 {
        text
    } else if exponent >= 0 {
        let split = (exponent + 1) as usize;
        format!("{}.{}", &text[..split], &text[split..])
    } else {
        format!("0.{}{}", "0".repeat((-(exponent + 1)) as usize), text)
    }
}

/// The legacy String.prototype HTML methods: `<tag attribute="value">string</tag>`, with `"`
/// in the value written as `&quot;` (Annex B.2.2.2 CreateHTML).
fn create_html(vm: &mut Vm, native: Native, this: Value, value: Value) -> VmResult<Value> {
    let (tag, attribute) = match native {
        Native::StringAnchor => ("a", "name"),
        Native::StringBig => ("big", ""),
        Native::StringBlink => ("blink", ""),
        Native::StringBold => ("b", ""),
        Native::StringFixed => ("tt", ""),
        Native::StringFontcolor => ("font", "color"),
        Native::StringFontsize => ("font", "size"),
        Native::StringItalics => ("i", ""),
        Native::StringLink => ("a", "href"),
        Native::StringSmall => ("small", ""),
        Native::StringStrike => ("strike", ""),
        Native::StringSub => ("sub", ""),
        _ => ("sup", ""),
    };
    let string = this_string(vm, this)?;
    let mut units: Vec<u16> = Vec::new();
    units.push(u16::from(b'<'));
    units.extend(tag.encode_utf16());
    if !attribute.is_empty() {
        let value = vm.coerce_js_string(value)?;
        let mut value_units = Vec::new();
        push_string_units(&mut value_units, &value)?;
        units.push(u16::from(b' '));
        units.extend(attribute.encode_utf16());
        units.extend("=\"".encode_utf16());
        for unit in value_units {
            if unit == u16::from(b'"') {
                units.extend("&quot;".encode_utf16());
            } else {
                units.push(unit);
            }
        }
        units.push(u16::from(b'"'));
    }
    units.push(u16::from(b'>'));
    push_string_units(&mut units, &string)?;
    units.extend("</".encode_utf16());
    units.extend(tag.encode_utf16());
    units.push(u16::from(b'>'));
    vm.units_value(&units)
}

/// Whether a function name can stand as the PropertyName of a NativeFunction: an optional
/// `get ` or `set `, then an IdentifierName or a well-known symbol's `[Symbol.name]`. A private
/// name, or a computed key that is no identifier, is left out.
fn native_function_name(name: &str) -> bool {
    let name = name
        .strip_prefix("get ")
        .or_else(|| name.strip_prefix("set "))
        .unwrap_or(name);
    if let Some(symbol) = name
        .strip_prefix("[Symbol.")
        .and_then(|rest| rest.strip_suffix(']'))
    {
        return crate::lexer::is_identifier_name(symbol);
    }
    crate::lexer::is_identifier_name(name)
}

fn this_string(vm: &mut Vm, this: Value) -> VmResult<JsStr> {
    if this.is_nullish() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "String.prototype method called on null or undefined",
        ));
    }
    vm.coerce_js_string(this)
}

/// As [`this_string`], without a copy.
fn this_text(vm: &mut Vm, this: Value) -> VmResult<StrRef> {
    let text = unread_text(vm, this)?;
    vm.heap.flat(text)?;
    Ok(text)
}

/// As [`this_text`], for a method that only needs the length and some units, or a part of it.
fn unread_text(vm: &mut Vm, this: Value) -> VmResult<StrRef> {
    if this.is_nullish() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "String.prototype method called on null or undefined",
        ));
    }
    vm.coerce_string_value(this)?
        .as_string()
        .ok_or(Exn(&Failure::Internal("string conversion")))
}

/// The length of an array-like receiver, up to 2^53 - 1.
fn array_index_length(vm: &mut Vm, receiver: Value) -> VmResult<u64> {
    Ok(array_like_length(vm, receiver)? as u64)
}

/// Reads `target[index]` for an index of any size up to 2^53 - 1.
fn get_index(vm: &mut Vm, target: Value, index: u64) -> VmResult<Value> {
    vm.get_keyed(target, Value::number(index as f64))
}

/// Reads `receiver[index]` if the index is present, as an own element or through the prototype.
pub(crate) fn present_element(vm: &mut Vm, receiver: Value, index: u64) -> VmResult<Option<Value>> {
    if let (Some(object), Ok(element)) = (receiver.as_object(), u32::try_from(index)) {
        let record = *vm.heap.object(object)?;
        if let Some(value) = vm.heap.element(&record, element)? {
            return Ok(Some(value));
        }
    }
    let key = Value::number(index as f64);
    if vm.has_property_op(key, receiver)?.as_bool() != Some(true) {
        return Ok(None);
    }
    vm.get_keyed(receiver, key).map(Some)
}

pub(crate) fn new_array(vm: &mut Vm) -> VmResult<ObjRef> {
    let proto = Value::object(vm.realm.array_proto);
    vm.heap.alloc_object(proto, Kind::Array).map_err(Exn::from)
}

/// Stores `value` at `index` of a new array. The element store rejects `u32::MAX`, and an index too
/// sparse for it is defined as a named property, which also extends the length.
pub(crate) fn store_element(vm: &mut Vm, array: ObjRef, index: u32, value: Value) -> VmResult<()> {
    if index == u32::MAX {
        return Err(vm.throw_error(ErrorKind::Range, "Invalid array length"));
    }
    if vm.heap.set_element(array, index, value)? {
        return Ok(());
    }
    create_data_index(vm, Value::object(array), u64::from(index), value)
}

/// Sets the length of `array` to `length` when the last indices were skipped as holes.
fn extend_length(vm: &mut Vm, array: ObjRef, length: u64) -> VmResult<()> {
    // ArrayCreate limits a new array's length to 2^32 - 1.
    let length = u32::try_from(length)
        .map_err(|_| vm.throw_error(ErrorKind::Range, "Invalid array length"))?;
    vm.store_array_length(array, length)?;
    Ok(())
}

/// Shared body of find, findIndex, findLast and findLastIndex.
fn array_find(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    reverse: bool,
    want_index: bool,
) -> VmResult<Value> {
    let length = array_index_length(vm, this)?;
    let predicate = arg(args, 0);
    if !vm.is_callable(predicate) {
        return Err(vm.throw_error(ErrorKind::Type, "predicate is not a function"));
    }
    let roots = [this, predicate, arg(args, 1), Value::UNDEFINED];
    vm.with_roots(&roots, |vm, at| {
        let mut work = Work::new();
        let step = if reverse {
            step_find::<true>
        } else {
            step_find::<false>
        };
        let mut rounds = array_rounds(step, at, length, reverse);
        let mut first = true;
        while next_element(&mut rounds, first, reverse) {
            first = false;
            work.add(vm, 1)?;
            let value = get_index(vm, vm.native_roots[at], rounds.index)?;
            vm.native_roots[at + 3] = value;
            let verdict = call_back(vm, &mut rounds, &[value])?;
            if vm.to_boolean(verdict)? {
                work.finish(vm)?;
                return Ok(if want_index {
                    Value::number(rounds.index as f64)
                } else {
                    vm.native_roots[at + 3]
                });
            }
        }
        work.finish(vm)?;
        Ok(if want_index {
            Value::number(-1.0)
        } else {
            Value::UNDEFINED
        })
    })
}

/// The loop of an array iteration method whose receiver, callback and `thisArg` are the roots from
/// `at`, over `length` elements. Several rounds of it may run in one [`call_back`].
pub(crate) fn array_rounds(
    step: fn(&mut Vm, &mut Rounds, Value, &mut [Value; 4]) -> usize,
    at: usize,
    length: u64,
    reverse: bool,
) -> Rounds {
    let mut rounds = Rounds::new(step, at, at + 1, Some(at + 2));
    rounds.index = if reverse { length } else { 0 };
    rounds.left = length;
    rounds
}

/// Goes to the next element, or gives `false` at the end.
pub(crate) fn next_element(rounds: &mut Rounds, first: bool, reverse: bool) -> bool {
    if rounds.left == 0 {
        return false;
    }
    rounds.left -= 1;
    if reverse {
        rounds.index -= 1;
    } else if !first {
        rounds.index += 1;
    }
    true
}

/// Calls the callback with `first`, the index and the receiver. When it returns, `rounds` tells
/// for which element the callback was called last, and the result is that of this call.
#[inline]
pub(crate) fn call_back(vm: &mut Vm, rounds: &mut Rounds, first: &[Value]) -> VmResult<Value> {
    let this = vm.native_roots[rounds.at];
    let position = Value::number(rounds.index as f64);
    match *first {
        [value] => vm.call_rounds(rounds, &[value, position, this]),
        [sum, value] => vm.call_rounds(rounds, &[sum, value, position, this]),
        _ => Err(Exn(&Failure::Internal("callback arguments"))),
    }
}

/// Goes to the next element of a [`Rounds`] step if it is an own element of the receiver, which
/// takes no script to read, and gives the element.
#[inline]
fn step_element(vm: &Vm, rounds: &mut Rounds, reverse: bool) -> Option<Value> {
    if rounds.left == 0 {
        return None;
    }
    let next = if reverse {
        rounds.index - 1
    } else {
        rounds.index + 1
    };
    let object = vm.native_roots[rounds.at].as_object()?;
    let record = vm.heap.object(object).ok()?;
    let value = vm.heap.element(record, u32::try_from(next).ok()?).ok()??;
    rounds.index = next;
    rounds.left -= 1;
    Some(value)
}

/// The arguments of the next call in a [`Rounds`] step.
#[inline]
pub(crate) fn step_args(vm: &Vm, rounds: &Rounds, value: Value, args: &mut [Value; 4]) -> usize {
    args[0] = value;
    args[1] = Value::number(rounds.index as f64);
    args[2] = vm.native_roots[rounds.at];
    3
}

/// For a built-in that takes each step itself.
pub(crate) fn step_none(_: &mut Vm, _: &mut Rounds, _: Value, _: &mut [Value; 4]) -> usize {
    0
}

fn step_for_each(vm: &mut Vm, rounds: &mut Rounds, _: Value, args: &mut [Value; 4]) -> usize {
    match step_element(vm, rounds, false) {
        Some(value) => step_args(vm, rounds, value, args),
        None => 0,
    }
}

/// Stores `value` in the plain array that a map or filter makes, which is its fourth root.
fn step_store(vm: &mut Vm, rounds: &Rounds, index: u64, value: Value) -> bool {
    let (Some(array), Ok(index)) = (
        vm.native_roots[rounds.at + 3].as_object(),
        u32::try_from(index),
    ) else {
        return false;
    };
    vm.heap.store_element(array, index, value) == Ok(true)
}

fn step_map(vm: &mut Vm, rounds: &mut Rounds, result: Value, args: &mut [Value; 4]) -> usize {
    let index = rounds.index;
    match step_element(vm, rounds, false) {
        Some(value) if step_store(vm, rounds, index, result) => step_args(vm, rounds, value, args),
        _ => 0,
    }
}

fn step_filter(vm: &mut Vm, rounds: &mut Rounds, verdict: Value, args: &mut [Value; 4]) -> usize {
    let (Some(value), Ok(kept)) = (step_element(vm, rounds, false), vm.to_boolean(verdict)) else {
        return 0;
    };
    if kept {
        if !step_store(vm, rounds, rounds.count, vm.native_roots[rounds.at + 4]) {
            return 0;
        }
        rounds.count += 1;
    }
    vm.native_roots[rounds.at + 4] = value;
    step_args(vm, rounds, value, args)
}

/// For a method that stops at the first verdict that is `stop`.
fn step_until<const STOP: bool>(
    vm: &mut Vm,
    rounds: &mut Rounds,
    verdict: Value,
    args: &mut [Value; 4],
) -> usize {
    if vm.to_boolean(verdict) != Ok(!STOP) {
        return 0;
    }
    step_for_each(vm, rounds, verdict, args)
}

fn step_find<const REVERSE: bool>(
    vm: &mut Vm,
    rounds: &mut Rounds,
    verdict: Value,
    args: &mut [Value; 4],
) -> usize {
    if vm.to_boolean(verdict) != Ok(false) {
        return 0;
    }
    let Some(value) = step_element(vm, rounds, REVERSE) else {
        return 0;
    };
    vm.native_roots[rounds.at + 3] = value;
    step_args(vm, rounds, value, args)
}

fn step_reduce<const REVERSE: bool>(
    vm: &mut Vm,
    rounds: &mut Rounds,
    result: Value,
    args: &mut [Value; 4],
) -> usize {
    let Some(value) = step_element(vm, rounds, REVERSE) else {
        return 0;
    };
    let position = Value::number(rounds.index as f64);
    *args = [result, value, position, vm.native_roots[rounds.at]];
    4
}

/// The callback argument of an array iteration method, which each of them checks first.
fn callback_arg(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let callback = arg(args, 0);
    if vm.is_callable(callback) {
        return Ok(callback);
    }
    Err(vm.throw_error(ErrorKind::Type, "callback is not a function"))
}

/// The object a map, filter, slice, splice or concat result is written into. A plain array is
/// written with the element store. An object a species constructor returned is written with
/// CreateDataPropertyOrThrow, which can refuse.
enum Output {
    Plain(ObjRef),
    Species(Value),
}

impl Output {
    /// An output that was a root while script ran.
    fn from_root(vm: &Vm, at: usize, plain: bool) -> Self {
        match (vm.native_roots[at], vm.native_roots[at].as_object()) {
            (_, Some(array)) if plain => Output::Plain(array),
            (object, _) => Output::Species(object),
        }
    }

    fn value(&self) -> Value {
        match self {
            Output::Plain(array) => Value::object(*array),
            Output::Species(object) => *object,
        }
    }

    fn store(&self, vm: &mut Vm, index: u64, value: Value) -> VmResult<()> {
        match self {
            Output::Plain(array) => store_index(vm, *array, index, value),
            Output::Species(object) => create_data_index(vm, *object, index, value),
        }
    }

    /// Stores the elements of `source` from `start` up to `end` in the places from `count` on,
    /// and leaves out those that are not there. Gives the place after the last one.
    fn append(
        &self,
        vm: &mut Vm,
        mut count: u64,
        source: Value,
        start: u64,
        end: u64,
    ) -> VmResult<u64> {
        let mut work = Work::new();
        let mut index = start;
        while index < end {
            if let Output::Plain(array) = *self {
                if u64::from(Heap::element_len(vm.heap.object(array)?)) == count {
                    let run = vm.append_run(array, source, index, end)?;
                    index += run;
                    count += run;
                    if index == end {
                        break;
                    }
                }
            }
            work.add(vm, 1)?;
            if let Some(value) = present_element(vm, source, index)? {
                self.store(vm, count, value)?;
            }
            index += 1;
            count += 1;
        }
        work.finish(vm)?;
        Ok(count)
    }

    /// Set(A, "length", length, true) for the methods that set the length of their result.
    fn set_length(&self, vm: &mut Vm, length: u64) -> VmResult<()> {
        match self {
            Output::Plain(array) => extend_length(vm, *array, length),
            Output::Species(object) => set_length(vm, *object, length),
        }
    }
}

/// ArraySpeciesCreate. The result is a plain array unless `original` is an array whose
/// constructor has a Symbol.species that is a constructor, which is constructed with `length`.
fn species_array(vm: &mut Vm, original: Value, length: u64) -> VmResult<Output> {
    let mut constructor = Value::UNDEFINED;
    if is_array_value(vm, original)? {
        constructor = vm.get_by_key(original, Key::Atom(names::CONSTRUCTOR))?;
        if vm.is_constructor(constructor) {
            // %Array% of another realm makes an array of this one.
            let realm = vm.function_realm(constructor)?;
            if realm != vm.realm_id && is_native_value(vm, constructor, Native::ArrayCtor) {
                constructor = Value::UNDEFINED;
            }
        }
        if constructor.as_object().is_some() {
            constructor = vm.get_by_key(constructor, Key::Atom(names::SPECIES))?;
            // What this realm's %Array% would construct is the plain array made below.
            if constructor == Value::NULL
                || is_native_value(vm, constructor, Native::ArrayCtor)
                    && vm.function_realm(constructor)? == vm.realm_id
            {
                constructor = Value::UNDEFINED;
            }
        }
    }
    if constructor.is_undefined() {
        let array = new_array(vm)?;
        extend_length(vm, array, length)?;
        return Ok(Output::Plain(array));
    }
    if !vm.is_constructor(constructor) {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "array species constructor is not a constructor",
        ));
    }
    let length = Value::number(length as f64);
    Ok(Output::Species(vm.construct_value(constructor, &[length])?))
}

/// IsConcatSpreadable: Symbol.isConcatSpreadable when it is set, and otherwise whether the value
/// is an array.
fn is_concat_spreadable(vm: &mut Vm, value: Value) -> VmResult<bool> {
    if value.as_object().is_none() {
        return Ok(false);
    }
    let flag = vm.get_by_key(value, Key::Atom(names::IS_CONCAT_SPREADABLE))?;
    if flag.is_undefined() {
        return is_array_value(vm, value);
    }
    vm.to_boolean(flag)
}

/// Array.prototype.forEach, which skips holes and returns undefined.
fn array_for_each(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let this = array_receiver(vm, this)?;
    let length = array_index_length(vm, this)?;
    let callback = callback_arg(vm, args)?;
    vm.with_roots(&[this, callback, arg(args, 1)], |vm, at| {
        let mut work = Work::new();
        let mut rounds = array_rounds(step_for_each, at, length, false);
        let mut first = true;
        while next_element(&mut rounds, first, false) {
            first = false;
            work.add(vm, 1)?;
            if let Some(value) = present_element(vm, vm.native_roots[at], rounds.index)? {
                call_back(vm, &mut rounds, &[value])?;
            }
        }
        work.finish(vm)?;
        Ok(Value::UNDEFINED)
    })
}

/// Array.prototype.map. The result has the same length, and holes stay holes.
fn array_map(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let this = array_receiver(vm, this)?;
    let length = array_index_length(vm, this)?;
    let callback = callback_arg(vm, args)?;
    let mapped = species_array(vm, this, length)?;
    let plain = matches!(mapped, Output::Plain(_));
    let roots = [this, callback, arg(args, 1), mapped.value()];
    vm.with_roots(&roots, |vm, at| {
        let mut work = Work::new();
        let step = if plain { step_map } else { step_none };
        let mut rounds = array_rounds(step, at, length, false);
        let mut first = true;
        while next_element(&mut rounds, first, false) {
            first = false;
            work.add(vm, 1)?;
            if let Some(value) = present_element(vm, vm.native_roots[at], rounds.index)? {
                let result = call_back(vm, &mut rounds, &[value])?;
                Output::from_root(vm, at + 3, plain).store(vm, rounds.index, result)?;
            }
        }
        work.finish(vm)?;
        Ok(vm.native_roots[at + 3])
    })
}

/// Array.prototype.filter, which keeps the present elements whose verdict is truthy.
fn array_filter(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let this = array_receiver(vm, this)?;
    let length = array_index_length(vm, this)?;
    let callback = callback_arg(vm, args)?;
    let kept = species_array(vm, this, 0)?;
    let plain = matches!(kept, Output::Plain(_));
    let roots = [this, callback, arg(args, 1), kept.value(), Value::UNDEFINED];
    vm.with_roots(&roots, |vm, at| {
        let mut work = Work::new();
        let step = if plain { step_filter } else { step_none };
        let mut rounds = array_rounds(step, at, length, false);
        let mut first = true;
        while next_element(&mut rounds, first, false) {
            first = false;
            work.add(vm, 1)?;
            let Some(value) = present_element(vm, vm.native_roots[at], rounds.index)? else {
                continue;
            };
            vm.native_roots[at + 4] = value;
            let verdict = call_back(vm, &mut rounds, &[value])?;
            if vm.to_boolean(verdict)? {
                let value = vm.native_roots[at + 4];
                Output::from_root(vm, at + 3, plain).store(vm, rounds.count, value)?;
                rounds.count += 1;
            }
        }
        work.finish(vm)?;
        Ok(vm.native_roots[at + 3])
    })
}

/// Shared body of some and every. Some stops at the first truthy verdict, every at the first
/// falsy one.
fn array_some_every(vm: &mut Vm, this: Value, args: &[Value], every: bool) -> VmResult<Value> {
    let this = array_receiver(vm, this)?;
    let length = array_index_length(vm, this)?;
    let callback = callback_arg(vm, args)?;
    vm.with_roots(&[this, callback, arg(args, 1)], |vm, at| {
        let mut work = Work::new();
        let step = if every {
            step_until::<false>
        } else {
            step_until::<true>
        };
        let mut rounds = array_rounds(step, at, length, false);
        let mut first = true;
        while next_element(&mut rounds, first, false) {
            first = false;
            work.add(vm, 1)?;
            let Some(value) = present_element(vm, vm.native_roots[at], rounds.index)? else {
                continue;
            };
            let verdict = call_back(vm, &mut rounds, &[value])?;
            if vm.to_boolean(verdict)? != every {
                work.finish(vm)?;
                return Ok(Value::bool(!every));
            }
        }
        work.finish(vm)?;
        Ok(Value::bool(every))
    })
}

/// Shared body of reduce and reduceRight. Without an initial value, the first present element
/// seeds the accumulator, and an array with no present element is a TypeError.
fn array_reduce(vm: &mut Vm, this: Value, args: &[Value], from_right: bool) -> VmResult<Value> {
    let this = array_receiver(vm, this)?;
    let length = array_index_length(vm, this)?;
    let callback = callback_arg(vm, args)?;
    let start = args.get(1).copied();
    let roots = [
        this,
        callback,
        Value::UNDEFINED,
        start.unwrap_or(Value::UNDEFINED),
    ];
    let mut started = start.is_some();
    vm.with_roots(&roots, |vm, at| {
        let mut work = Work::new();
        let step = if from_right {
            step_reduce::<true>
        } else {
            step_reduce::<false>
        };
        let mut rounds = array_rounds(step, at, length, from_right);
        let mut first = true;
        while next_element(&mut rounds, first, from_right) {
            first = false;
            work.add(vm, 1)?;
            let Some(value) = present_element(vm, vm.native_roots[at], rounds.index)? else {
                continue;
            };
            vm.native_roots[at + 3] = if started {
                call_back(vm, &mut rounds, &[vm.native_roots[at + 3], value])?
            } else {
                value
            };
            started = true;
        }
        work.finish(vm)?;
        if started {
            return Ok(vm.native_roots[at + 3]);
        }
        Err(vm.throw_error(
            ErrorKind::Type,
            "Reduce of empty array with no initial value",
        ))
    })
}

/// Array.prototype.shift.
fn array_shift(vm: &mut Vm, this: Value) -> VmResult<Value> {
    if let Some(value) = vm.try_shift_packed_array(this)? {
        return Ok(value);
    }
    let object = array_receiver(vm, this)?;
    let length = array_index_length(vm, object)?;
    if length == 0 {
        set_length(vm, object, 0)?;
        return Ok(Value::UNDEFINED);
    }
    let first = vm.get_by_key(object, Key::Index(0))?;
    let mut work = Work::new();
    for index in 1..length {
        work.add(vm, 1)?;
        match present_element(vm, object, index)? {
            Some(value) => set_index(vm, object, index - 1, value)?,
            None => delete_index(vm, object, index - 1)?,
        }
    }
    work.finish(vm)?;
    delete_index(vm, object, length - 1)?;
    set_length(vm, object, length - 1)?;
    Ok(first)
}

/// Array.prototype.unshift.
fn array_unshift(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let object = array_receiver(vm, this)?;
    let length = length_before_append(vm, object, args.len())?;
    let count = args.len() as u64;
    let end = length + count;
    if count > 0 && !vm.try_replace_elements(object, length, 0, 0, args)? {
        let mut work = Work::new();
        for from in (0..length).rev() {
            work.add(vm, 1)?;
            match present_element(vm, object, from)? {
                Some(value) => set_index(vm, object, from + count, value)?,
                None => delete_index(vm, object, from + count)?,
            }
        }
        work.finish(vm)?;
        for (offset, &value) in args.iter().enumerate() {
            set_index(vm, object, offset as u64, value)?;
        }
    }
    set_length(vm, object, end)?;
    Ok(Value::number(end as f64))
}

/// Array.prototype.reverse.
fn array_reverse(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let object = array_receiver(vm, this)?;
    let length = array_index_length(vm, object)?;
    if vm.try_reverse_elements(object, length)? {
        return Ok(object);
    }
    let mut work = Work::new();
    for lower in 0..length / 2 {
        work.add(vm, 1)?;
        let upper = length - 1 - lower;
        let lower_value = present_element(vm, object, lower)?;
        let upper_value = present_element(vm, object, upper)?;
        match (lower_value, upper_value) {
            (Some(low), Some(high)) => {
                set_index(vm, object, lower, high)?;
                set_index(vm, object, upper, low)?;
            }
            (None, Some(high)) => {
                set_index(vm, object, lower, high)?;
                delete_index(vm, object, upper)?;
            }
            (Some(low), None) => {
                delete_index(vm, object, lower)?;
                set_index(vm, object, upper, low)?;
            }
            (None, None) => {}
        }
    }
    work.finish(vm)?;
    Ok(object)
}

/// Array.prototype.splice. The removed elements form a plain array, since @@species is not
/// modeled.
fn array_splice(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let object = array_receiver(vm, this)?;
    let length = array_like_length(vm, object)? as u64;
    let start = relative_index(number_arg(vm, args, 0)?, length as usize) as u64;
    let items = args.get(2..).unwrap_or(&[]);
    let delete_count = match args.len() {
        0 => 0,
        1 => length - start,
        _ => integer_arg(vm, args, 1)?.clamp(0.0, (length - start) as f64) as u64,
    };
    let item_count = items.len() as u64;
    if length - delete_count + item_count > MAX_SAFE_INTEGER_LENGTH {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Array length exceeds the safe integer limit",
        ));
    }
    let removed = species_array(vm, object, delete_count)?;
    let mut work = Work::new();
    removed.append(vm, 0, object, start, start + delete_count)?;
    removed.set_length(vm, delete_count)?;
    let new_length = length - delete_count + item_count;
    if vm.try_replace_elements(object, length, start, delete_count, items)? {
        work.finish(vm)?;
        set_length(vm, object, new_length)?;
        return Ok(removed.value());
    }
    if item_count < delete_count {
        for from in start..length - delete_count {
            work.add(vm, 1)?;
            let to = from + item_count;
            match present_element(vm, object, from + delete_count)? {
                Some(value) => set_index(vm, object, to, value)?,
                None => delete_index(vm, object, to)?,
            }
        }
        for index in (length - delete_count + item_count..length).rev() {
            work.add(vm, 1)?;
            delete_index(vm, object, index)?;
        }
    } else if item_count > delete_count {
        for k in (start + 1..=length - delete_count).rev() {
            work.add(vm, 1)?;
            let to = k + item_count - 1;
            match present_element(vm, object, k + delete_count - 1)? {
                Some(value) => set_index(vm, object, to, value)?,
                None => delete_index(vm, object, to)?,
            }
        }
    }
    work.finish(vm)?;
    for (offset, &value) in items.iter().enumerate() {
        set_index(vm, object, start + offset as u64, value)?;
    }
    set_length(vm, object, new_length)?;
    Ok(removed.value())
}

/// A sort of texts that can have more units to compare than this is one that can be stopped.
const LONG_SORT: u64 = 1 << 28;

/// The places of the values in the order of their string values.
fn text_order(vm: &mut Vm, values: &[Value]) -> VmResult<Vec<u32>> {
    // Strings are compared where they are, and other values need theirs made.
    let mut made = Vec::new();
    if values.iter().all(|value| value.as_string().is_some()) {
        for text in values.iter().filter_map(|value| value.as_string()) {
            vm.heap.flat(text)?;
        }
    } else {
        made.try_reserve_exact(values.len())
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        for &value in values {
            made.push(vm.coerce_js_string(value)?);
        }
    }
    // The first units of a string decide most comparisons without a look at the string.
    let mut texts: Vec<(u64, u32, &JsStr)> = Vec::new();
    texts
        .try_reserve_exact(values.len())
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    for (index, value) in values.iter().enumerate() {
        let text = match (made.get(index), value.as_string()) {
            (Some(text), _) => text,
            (None, Some(text)) => vm.heap.string(text)?,
            _ => return Err(Exn(&Failure::Internal("sort key"))),
        };
        texts.push((0, index as u32, text));
    }
    let narrow = texts
        .iter()
        .all(|(_, _, text)| matches!(text, JsStr::Latin1(_)));
    let (count, bits) = if narrow { (8, 8) } else { (4, 16) };
    for (first, _, text) in &mut texts {
        *first = (0..count).fold(0, |units, at| {
            units << bits | u64::from(text.unit(at).unwrap_or(0))
        });
    }
    let order = |(x, _, left): &(u64, u32, &JsStr), (y, _, right): &(u64, u32, &JsStr)| {
        x.cmp(y).then_with(|| left.cmp_units(right))
    };
    let longest = texts.iter().map(|(_, _, text)| text.len()).max();
    let steps = texts.len() as u64 * u64::from(texts.len().max(1).ilog2() + 1);
    let most = steps.saturating_mul(longest.unwrap_or(0) as u64 + 1);
    if most <= LONG_SORT {
        vm.need(texts.len() * size_of::<(u64, u32, &JsStr)>())?;
        texts.sort_by(order);
        let places = texts.iter().map(|&(_, index, _)| index).collect();
        vm.charge_native_work(steps)?;
        return Ok(places);
    }
    // One that can take long is stopped at a deadline, for which the texts are looked up each time.
    drop(texts);
    vm.need(values.len() * 2 * size_of::<u32>())?;
    let mut merge = Merge::new(values.len());
    let mut work = Work::new();
    while let Some((left, right)) = merge.next_pair() {
        let text = |place: usize| -> VmResult<&JsStr> {
            match (made.get(place), values[place].as_string()) {
                (Some(text), _) => Ok(text),
                (None, Some(text)) => Ok(vm.heap.string(text)?),
                _ => Err(Exn(&Failure::Internal("sort key"))),
            }
        };
        let (left, right) = (text(left)?, text(right)?);
        let after = left.cmp_units(right).is_gt();
        let units = left.len().min(right.len()) + 1;
        merge.decide(after);
        work.add(vm, units)?;
    }
    Ok(merge.order)
}

/// The values in sorted order: undefined values last, and the rest by `comparator` or, when it is
/// undefined, by their string values. The sort is stable. `object` is what the caller will write
/// to, which can move.
fn sorted_values(
    vm: &mut Vm,
    mut values: Vec<Value>,
    comparator: Value,
    object: &mut Value,
) -> VmResult<Vec<Value>> {
    let total = values.len();
    values.retain(|value| !value.is_undefined());
    let order = if comparator.is_undefined() {
        text_order(vm, &values)?
    } else {
        let count = values.len();
        values.extend_from_slice(&[comparator, *object]);
        let merge;
        (values, merge) = vm.with_roots(&values, |vm, at| {
            let merge = sort_roots(vm, Merge::new(count), at, at + count)?;
            *object = vm.native_roots[at + count + 1];
            Ok((vm.native_roots.split_off(at), merge))
        })?;
        merge.order
    };
    let mut sorted = Vec::new();
    sorted
        .try_reserve_exact(total)
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    sorted.extend(order.iter().map(|&index| values[index as usize]));
    sorted.resize(total, Value::UNDEFINED);
    Ok(sorted)
}

/// Array.prototype.toSorted: the sorted values of a copy, with holes read as undefined.
fn array_to_sorted(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let comparator = arg(args, 0);
    if !comparator.is_undefined() && !vm.is_callable(comparator) {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "The comparison function must be either a function or undefined",
        ));
    }
    let mut object = array_receiver(vm, this)?;
    let length = array_index_length(vm, object)?;
    array_create_length(vm, length)?;
    let values = read_all(vm, object)?;
    let sorted = sorted_values(vm, values, comparator, &mut object)?;
    array_of_values(vm, &sorted)
}

/// ArrayCreate's limit: a new array's length is at most 2^32 - 1, and a larger one is a RangeError.
pub(crate) fn array_create_length(vm: &mut Vm, length: u64) -> VmResult<()> {
    if length > u64::from(u32::MAX) {
        return Err(vm.throw_error(ErrorKind::Range, "Invalid array length"));
    }
    Ok(())
}

/// Array.prototype.toReversed.
fn array_to_reversed(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let object = array_receiver(vm, this)?;
    let length = array_index_length(vm, object)?;
    array_create_length(vm, length)?;
    let mut values = Vec::new();
    if vm.read_run(object, 0, length, &mut values)? == length {
        values.reverse();
        return array_of_values(vm, &values);
    }
    // The elements are read from the end, so each Get happens in the order the spec gives.
    values.clear();
    let mut work = Work::new();
    for index in (0..length).rev() {
        work.add(vm, 1)?;
        let value = get_index(vm, object, index)?;
        vm.push_within(&mut values, value)?;
    }
    work.finish(vm)?;
    array_of_values(vm, &values)
}

/// Array.prototype.with.
fn array_with(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let object = array_receiver(vm, this)?;
    let length = array_index_length(vm, object)?;
    array_create_length(vm, length)?;
    let relative = integer_arg(vm, args, 0)?;
    let actual = if relative >= 0.0 {
        relative
    } else {
        length as f64 + relative
    };
    if actual < 0.0 || actual >= length as f64 {
        return Err(vm.throw_error(ErrorKind::Range, "Invalid index"));
    }
    // The replaced element is not read, so its getter does not run.
    let replaced = actual as u64;
    let replacement = arg(args, 1);
    let mut values = Vec::new();
    read_range(vm, object, 0, replaced, &mut values)?;
    values.push(replacement);
    read_range(vm, object, replaced + 1, length, &mut values)?;
    array_of_values(vm, &values)
}

/// Array.prototype.toSpliced.
fn array_to_spliced(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let object = array_receiver(vm, this)?;
    let total = array_like_length(vm, object)?;
    let start = relative_index(number_arg(vm, args, 0)?, total);
    let items = args.get(2..).unwrap_or(&[]);
    let skip = match args.len() {
        0 => 0,
        1 => total - start,
        _ => integer_arg(vm, args, 1)?.clamp(0.0, (total - start) as f64) as usize,
    };
    let output_length = ((total - skip) as u64).saturating_add(items.len() as u64);
    if output_length > MAX_SAFE_INTEGER_LENGTH {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Array length exceeds the safe integer limit",
        ));
    }
    array_create_length(vm, output_length)?;
    let mut values = Vec::new();
    read_range(vm, object, 0, start as u64, &mut values)?;
    values.extend_from_slice(items);
    read_range(vm, object, (start + skip) as u64, total as u64, &mut values)?;
    array_of_values(vm, &values)
}

/// Every element of `object` in order, read with Get. Holes read as undefined.
fn read_all(vm: &mut Vm, object: Value) -> VmResult<Vec<Value>> {
    let length = array_index_length(vm, object)?;
    let mut values = Vec::new();
    read_range(vm, object, 0, length, &mut values)?;
    Ok(values)
}

/// Appends the elements of an array-like from `start` up to `end` to `values`, each by a Get.
fn read_range(
    vm: &mut Vm,
    object: Value,
    start: u64,
    end: u64,
    values: &mut Vec<Value>,
) -> VmResult<()> {
    let mut work = Work::new();
    let mut index = start;
    while index < end {
        index += vm.read_run(object, index, end, values)?;
        if index < end {
            work.add(vm, 1)?;
            let value = get_index(vm, object, index)?;
            vm.push_within(values, value)?;
            index += 1;
        }
    }
    work.finish(vm)
}

/// A new array holding `values` in order.
pub(crate) fn array_of_values(vm: &mut Vm, values: &[Value]) -> VmResult<Value> {
    let array = new_array(vm)?;
    // All elements are known up front. Avoid the doubling copies and retired
    // dense runs that repeated appends would leave behind until the next GC.
    let length = u32::try_from(values.len()).map_err(|_| Exn::OUT_OF_MEMORY)?;
    if length != 0 {
        vm.heap.reserve_element_capacity(array, length)?;
        vm.heap.append_cells(array, values)?;
    }
    Ok(Value::object(array))
}

/// IsArray for a value.
pub(crate) fn is_array_value(vm: &mut Vm, value: Value) -> VmResult<bool> {
    let Some(mut object) = value.as_object() else {
        return Ok(false);
    };
    // A target is older than its proxy, so this ends.
    loop {
        match vm.heap.object(object)?.kind {
            Kind::Array => return Ok(true),
            Kind::Proxy { target, handler } => {
                if handler == NO_OBJECT {
                    return Err(vm.throw_error(
                        ErrorKind::Type,
                        "Cannot perform IsArray on a revoked proxy",
                    ));
                }
                vm.charge_native_work(1)?;
                object = ObjRef(target);
            }
            _ => return Ok(false),
        }
    }
}

/// FlattenIntoArray: appends the present elements of `source` to `out`. Arrays are flattened
/// while `depth` lasts.
fn flatten_into(
    vm: &mut Vm,
    out: &mut Vec<Value>,
    source: Value,
    length: u64,
    depth: f64,
) -> VmResult<()> {
    vm.check_native_stack()?;
    let mut work = Work::new();
    for index in 0..length {
        work.add(vm, 1)?;
        let Some(element) = present_element(vm, source, index)? else {
            continue;
        };
        if depth > 0.0 && is_array_value(vm, element)? {
            let inner = array_index_length(vm, element)?;
            flatten_into(vm, out, element, inner, depth - 1.0)?;
        } else {
            vm.push_within(out, element)?;
        }
    }
    work.finish(vm)
}

thread_local! {
    /// The state of the generator behind Math.random, seeded from the clock on first use.
    static RANDOM_STATE: core::cell::Cell<u64> = core::cell::Cell::new(seed_from_clock());
}

fn seed_from_clock() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos() as u64);
    // xorshift must not start at zero.
    nanos | 1
}

/// A value in [0, 1) from an xorshift64* generator, which is enough for Math.random.
fn random_unit() -> f64 {
    RANDOM_STATE.with(|state| {
        let mut x = state.get();
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        state.set(x);
        let bits = x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11;
        bits as f64 / (1u64 << 53) as f64
    })
}

/// Math.f16round: the nearest IEEE 754 half-precision value, ties to even. Values at or above
/// 65520 round to infinity.
fn round_to_f16(value: f64) -> f64 {
    if !value.is_finite() || value == 0.0 {
        return value;
    }
    let magnitude = value.abs();
    // The exponent of the leading bit, corrected for log2's rounding. Subnormal values share the
    // exponent -14, so their quantum is 2^-24.
    let mut exponent = magnitude.log2().floor();
    if 2f64.powf(exponent) > magnitude {
        exponent -= 1.0;
    }
    if 2f64.powf(exponent + 1.0) <= magnitude {
        exponent += 1.0;
    }
    let quantum = 2f64.powf(exponent.max(-14.0) - 10.0);
    let rounded = (magnitude / quantum).round_ties_even() * quantum;
    let result = if rounded > 65504.0 {
        f64::INFINITY
    } else {
        rounded
    };
    result.copysign(value)
}

/// thisSymbolValue: the symbol a receiver holds, or a TypeError for any other receiver.
fn this_symbol(vm: &mut Vm, this: Value) -> VmResult<u32> {
    match primitive_data(vm, this)?.as_symbol() {
        Some(symbol) => Ok(symbol),
        None => Err(vm.throw_error(
            ErrorKind::Type,
            "Symbol.prototype method requires that 'this' be a Symbol",
        )),
    }
}

/// SymbolDescriptiveString: "Symbol(description)", with an empty description when there is none.
fn symbol_descriptive_string(vm: &mut Vm, symbol: u32) -> VmResult<Value> {
    let mut units: Vec<u16> = "Symbol(".encode_utf16().collect();
    if let Some(text) = vm.heap.atoms.description(Atom(symbol)) {
        vm.need(text.len() * 2)?;
        text.push_units_to(&mut units);
    }
    units.push(u16::from(b')'));
    vm.units_value(&units)
}

/// SetIntegrityLevel. The object stops extending first. Each own property then becomes
/// non-configurable, and a frozen object's data properties read-only. A refused definition throws.
pub(crate) fn set_integrity_level(vm: &mut Vm, object: ObjRef, frozen: bool) -> VmResult<()> {
    // A typed array over a resizable buffer is not fixed-length, and so cannot be frozen.
    if let Some(view) = crate::typed_array::view(vm, object)? {
        if frozen && crate::typed_array::buffer_max_length(vm, view.buffer)?.is_some() {
            return Err(vm.throw_error(
                ErrorKind::Type,
                "Cannot freeze a typed array over a resizable buffer",
            ));
        }
    }
    if !vm.prevent_extensions_object(object)? {
        return Err(vm.throw_error(ErrorKind::Type, "Cannot prevent extensions"));
    }
    for key in vm.own_keys(object)? {
        vm.tick()?;
        let mut desc = PropertyDescriptor {
            configurable: Some(false),
            ..PropertyDescriptor::default()
        };
        if frozen {
            let Some(current) = own_descriptor(vm, object, key)? else {
                continue;
            };
            if current.is_data() {
                desc.writable = Some(false);
            }
        }
        if !vm.define_property(object, key, desc)? {
            return Err(vm.throw_error(ErrorKind::Type, "Cannot redefine property"));
        }
    }
    Ok(())
}

/// TestIntegrityLevel: whether `object` is non-extensible and its properties are non-configurable,
/// and read-only as well for a frozen check.
fn test_integrity_level(vm: &mut Vm, object: ObjRef, frozen: bool) -> VmResult<bool> {
    if vm.is_extensible_object(object)? {
        return Ok(false);
    }
    for key in vm.own_keys(object)? {
        vm.tick()?;
        let Some(current) = own_descriptor(vm, object, key)? else {
            continue;
        };
        if current.configurable == Some(true) {
            return Ok(false);
        }
        if frozen && current.is_data() && current.writable == Some(true) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The dynamic function constructors. The parameters and the body join into one function
/// expression that starts with `keyword`, and the source must parse as exactly one function.
fn dynamic_function_of(vm: &mut Vm, args: &[Value], keyword: &str) -> VmResult<Value> {
    // Two arguments never touch, so each has its own surrogate pairs.
    let mut parts = Vec::new();
    parts
        .try_reserve_exact(args.len())
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    let mut length = 0;
    for &arg in args {
        let part = vm.coerce_js_string(arg)?;
        length += part.len() + 1;
        parts.push(part);
    }
    if length > vm.limits.source_bytes {
        return Err(Exn::OUT_OF_MEMORY);
    }
    let body = parts.pop();
    let assemble = |params: &[JsStr], body: Option<&JsStr>| {
        let mut text = String::with_capacity(length + keyword.len() + 20);
        let mut lone = Vec::new();
        text.push('(');
        text.push_str(keyword);
        text.push_str(" anonymous(");
        for (index, param) in params.iter().enumerate() {
            if index > 0 {
                text.push(',');
            }
            param.push_source_text(&mut text, &mut lone);
        }
        text.push_str("\n) {\n");
        if let Some(body) = body {
            body.push_source_text(&mut text, &mut lone);
        }
        text.push_str("\n})");
        (text, lone)
    };
    // The parameters and the body must each parse alone (ECMA-262 20.2.1.1.1 steps 14 to 17), so
    // neither can close or comment out the text between them. A list of plain names, the common
    // case, cannot do so.
    let plain = |param: &JsStr| match param {
        JsStr::Latin1(bytes) => bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$' | b',' | b' ')),
        JsStr::Utf16(_) => false,
    };
    if !parts.iter().all(plain) {
        crate::check_dynamic_function(vm, assemble(&parts, None))?;
        crate::check_dynamic_function(vm, assemble(&[], body.as_ref()))?;
    }
    crate::dynamic_function(vm, assemble(&parts, body.as_ref()))
}

/// Whether `value` is a non-strict function, the only kind whose `caller` and `arguments` can be
/// read rather than throwing.
pub(crate) fn is_sloppy_function(vm: &Vm, value: Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    match vm.heap.object(object).map(|record| record.kind) {
        Ok(Kind::Closure { code, .. }) => vm.codes.get(code as usize).is_some_and(|code| {
            // Only plain sloppy functions have the legacy behaviour: arrows, methods,
            // generators, async functions and classes are restricted (ECMA-262 17.1).
            !code.is_strict
                && !code.is_arrow
                && !code.is_method
                && !code.is_generator
                && !code.is_async
                && !code.is_class_constructor
        }),
        _ => false,
    }
}

/// %TypedArray%.prototype.{values,keys,entries} must validate the receiver
/// and its current buffer bounds before creating an Array Iterator. Reusing
/// Array.prototype's coercing entry point alone incorrectly accepts any object.
fn typed_array_iterator(vm: &mut Vm, this: Value, kind: u8) -> VmResult<Value> {
    let method = match kind {
        0 => "%TypedArray%.prototype.values",
        1 => "%TypedArray%.prototype.keys",
        _ => "%TypedArray%.prototype.entries",
    };
    crate::typed_array_methods::validate(vm, this, method)?;
    array_iterator(vm, this, kind)
}

/// The iterator object of Array.prototype.values, keys and entries. `kind` is 0, 1 or 2.
pub(crate) fn array_iterator(vm: &mut Vm, this: Value, kind: u8) -> VmResult<Value> {
    let target = array_receiver(vm, this)?;
    let proto = vm.realm.array_iterator_proto;
    new_iterator(vm, proto, target, OVER_ARRAY + u32::from(kind))
}

/// An iterator result object, `{ value, done }`.
/// Whether `this` is an object that holds the internal slot `slot` itself. An iterator's state
/// lives in hidden own properties, so an object that only inherits them is not an iterator.
pub(crate) fn has_own_slot(vm: &Vm, this: Value, slot: crate::heap::Atom) -> VmResult<bool> {
    match this.as_object() {
        Some(object) => Ok(vm.heap.get_own(object, slot)?.is_some()),
        None => Ok(false),
    }
}

pub(crate) fn iter_result(vm: &mut Vm, value: Value, done: bool) -> VmResult<Value> {
    let proto = vm.realm.object_proto;
    let object = match vm.result_shape {
        Some(shape) => vm
            .heap
            .alloc_with_shape(proto, shape, [value, Value::bool(done)])?,
        None => {
            let object = vm.heap.alloc_object(Value::object(proto), Kind::Ordinary)?;
            vm.heap.add_property(object, names::VALUE, value)?;
            vm.heap
                .add_property(object, names::DONE, Value::bool(done))?;
            vm.result_shape = Some(vm.heap.object(object)?.shape);
            object
        }
    };
    Ok(Value::object(object))
}

/// The result object for a step of a built-in iterator.
fn step_result(vm: &mut Vm, step: VmResult<Option<Value>>) -> VmResult<Value> {
    let step = step?;
    iter_result(vm, step.unwrap_or(Value::UNDEFINED), step.is_none())
}

/// One step of `iterator` when the built-in `id` is the `next` of a built-in iterator: its value,
/// or `None` at the end.
#[inline]
pub(crate) fn step_built_in(
    vm: &mut Vm,
    id: u16,
    iterator: Value,
) -> Option<VmResult<Option<Value>>> {
    let native = *ALL.get(usize::from(id))?;
    if !matches!(
        native,
        Native::ArrayIteratorNext
            | Native::GeneratorNext
            | Native::IteratorHelperNext
            | Native::IteratorWrapNext
            | Native::MapIteratorNext
            | Native::SetIteratorNext
            | Native::StringIteratorNext
    ) {
        return None;
    }
    if let Err(error) = vm.check_native_reentry() {
        return Some(Err(error));
    }
    // As for the call of any built-in: a getter or a trap may run while this holds values.
    vm.native_depth += 1;
    vm.gc_inhibit += 1;
    let step = match native {
        Native::ArrayIteratorNext => array_iterator_step(vm, iterator),
        Native::GeneratorNext => vm.step_generator(iterator),
        Native::IteratorHelperNext => crate::iterator_helpers::helper_next_value(vm, iterator),
        Native::IteratorWrapNext => crate::iterator_helpers::wrap_next_value(vm, iterator),
        Native::MapIteratorNext => crate::collections::iterator_step(vm, iterator, OVER_MAP),
        Native::SetIteratorNext => crate::collections::iterator_step(vm, iterator, OVER_SET),
        _ => string_iterator_step(vm, iterator),
    };
    vm.gc_inhibit -= 1;
    vm.native_depth -= 1;
    Some(step)
}

/// An iterator over an array or a collection: `target`, the next index and what it gives, which
/// are its first three slots.
pub(crate) fn new_iterator(
    vm: &mut Vm,
    proto: ObjRef,
    target: Value,
    kind: u32,
) -> VmResult<Value> {
    let values = [target, Value::number(0.0), Value::number(f64::from(kind))];
    let iterator = match vm.iterator_shape {
        Some(shape) => vm.heap.alloc_with_shape(proto, shape, values)?,
        None => {
            let iterator = vm.heap.alloc_object(Value::object(proto), Kind::Ordinary)?;
            for (name, value) in [names::ITER_TARGET, names::ITER_INDEX, names::ITER_KIND]
                .into_iter()
                .zip(values)
            {
                vm.heap
                    .add_property_with(iterator, name, value, ATTR_WRITABLE)?;
            }
            vm.iterator_shape = Some(vm.heap.object(iterator)?.shape);
            iterator
        }
    };
    Ok(Value::object(iterator))
}

/// What is added to the kind of an iterator over each of these, which no other `next` accepts.
pub(crate) const OVER_ARRAY: u32 = 0;
pub(crate) const OVER_MAP: u32 = 4;
pub(crate) const OVER_SET: u32 = 8;

/// An iterator that [`new_iterator`] made: its target, the next index, and whether it gives the
/// keys (0), the values (1) or both (2), or for an array the values, the keys or both.
pub(crate) struct Walk {
    pub iterator: ObjRef,
    pub target: Value,
    pub index: f64,
    pub kind: u32,
}

/// The state of `this` if it is an iterator over `over`. An object that only inherits the slots
/// is not an iterator.
pub(crate) fn walk_of(vm: &Vm, this: Value, over: u32) -> VmResult<Option<Walk>> {
    let Some(object) = this.as_object() else {
        return Ok(None);
    };
    let record = vm.heap.object(object)?;
    if Some(record.shape) != vm.iterator_shape
        && vm.heap.own_slot(record, names::ITER_KIND) != Some(2)
    {
        return Ok(None);
    }
    let kind = vm.heap.slot_value(record, 2)?.as_number().unwrap_or(0.0) as u32;
    if kind & !3 != over {
        return Ok(None);
    }
    Ok(Some(Walk {
        iterator: object,
        target: vm.heap.slot_value(record, 0)?,
        index: vm.heap.slot_value(record, 1)?.as_number().unwrap_or(0.0),
        kind: kind & 3,
    }))
}

/// %ArrayIteratorPrototype%.next: the next value of an array iterator.
fn array_iterator_step(vm: &mut Vm, this: Value) -> VmResult<Option<Value>> {
    let Some(Walk {
        iterator,
        target,
        index,
        kind,
    }) = walk_of(vm, this, OVER_ARRAY)?
    else {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Array Iterator next called on incompatible receiver",
        ));
    };
    if target.is_undefined() {
        return Ok(None);
    }
    let index = index as u64;
    // An element of an Array is within its length, and nothing can shadow it.
    if let (Some(object), Ok(at), 0) = (target.as_object(), u32::try_from(index), kind) {
        let record = *vm.heap.object(object)?;
        if record.kind == Kind::Array {
            if let Some(element) = vm.heap.element(&record, at)? {
                vm.heap
                    .set_slot_value(iterator, 1, Value::number((index + 1) as f64))?;
                return Ok(Some(element));
            }
        } else {
            let element = crate::typed_array::plain_get(vm, &record, at);
            if !element.is_hole() {
                vm.heap
                    .set_slot_value(iterator, 1, Value::number((index + 1) as f64))?;
                return Ok(Some(element));
            }
        }
    }
    // A typed array that has gone out of bounds ends the iteration with a TypeError.
    let view = match target.as_object() {
        Some(object) => crate::typed_array::view(vm, object)?,
        None => None,
    };
    let length = match view {
        Some(view) => match view.length(vm)? {
            Some(length) => length as u64,
            None => {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Array Iterator over a typed array that is out of bounds",
                ));
            }
        },
        None => array_index_length(vm, target)?,
    };
    if index >= length {
        vm.heap.set_slot_value(iterator, 0, Value::UNDEFINED)?;
        return Ok(None);
    }
    vm.heap
        .set_slot_value(iterator, 1, Value::number((index + 1) as f64))?;
    let key = Value::number(index as f64);
    if kind == 1 {
        return Ok(Some(key));
    }
    let element = get_index(vm, target, index)?;
    if kind == 0 {
        return Ok(Some(element));
    }
    array_of_values(vm, &[key, element]).map(Some)
}

/// The next value of `iterator` if it is over the values of an Array, `next` is the original method
/// and the element is there. Otherwise a hole, and nothing has changed. Most steps of `for`-`of`
/// loops are of this kind.
#[inline(never)]
pub(crate) fn next_of_plain_array(vm: &mut Vm, iterator: Value, next: Value) -> Value {
    let (Some(iterator), Some(next), Some(shape)) =
        (iterator.as_object(), next.as_object(), vm.iterator_shape)
    else {
        return Value::HOLE;
    };
    let own = match vm.heap.object(next).map(|next| next.kind) {
        Ok(Kind::Native(id, realm)) => {
            realm == vm.realm_id && is_native(id, Native::ArrayIteratorNext)
        }
        _ => false,
    };
    if !own {
        return Value::HOLE;
    }
    // An iterator of this shape has a target, an index and a kind.
    let kind = Value::number(f64::from(OVER_ARRAY));
    vm.heap
        .step_over_array(iterator, shape, kind)
        .unwrap_or_else(|| step_over_typed_array(vm, iterator, shape, kind).unwrap_or(Value::HOLE))
}

/// [`Heap::step_over_array`] for a typed array of Numbers.
#[inline(never)]
fn step_over_typed_array(vm: &mut Vm, iterator: ObjRef, shape: u32, kind: Value) -> Option<Value> {
    let (target, index) = vm.heap.walk_state(iterator, shape, kind)?;
    let value = crate::typed_array::plain_get(vm, vm.heap.object(target).ok()?, index);
    if !value.is_hole() {
        let next = Value::number(f64::from(index) + 1.0);
        vm.heap.set_slot_value(iterator, 1, next).ok()?;
    }
    Some(value)
}

/// Appends to the array `target` the values that `iterator`, whose `next` method is `next`, has
/// left before a hole or its end, if it is an iterator over the values of an Array or of a typed
/// array. No script runs for any of them.
pub(crate) fn append_plain_array(
    vm: &mut Vm,
    iterator: Value,
    next: Value,
    target: Value,
) -> VmResult<()> {
    let Some(target) = target.as_object() else {
        return Ok(());
    };
    take_run(vm, iterator, next, |vm, source, start| {
        if vm.heap.object(source)?.kind == Kind::Array {
            let count = vm.heap.append_values(target, source, start)?;
            vm.charge_native_work(u64::from(count))?;
            return Ok(count);
        }
        let mut values = Vec::new();
        read_typed_run(vm, source, start, &mut values)?;
        vm.heap.append_cells(target, &values)?;
        Ok(values.len() as u32)
    })
}

/// The same for a list of values.
pub(crate) fn read_plain_array(
    vm: &mut Vm,
    iterator: Value,
    next: Value,
    values: &mut Vec<Value>,
) -> VmResult<()> {
    take_run(vm, iterator, next, |vm, source, start| {
        if vm.heap.object(source)?.kind == Kind::Array {
            let start = u64::from(start);
            return Ok(vm.read_run(Value::object(source), start, u64::MAX, values)? as u32);
        }
        read_typed_run(vm, source, start, values)
    })
}

/// Calls `take` with the target and the index of `iterator`, if it is an iterator over the values
/// of an array, and moves it on by the count that this gives.
fn take_run(
    vm: &mut Vm,
    iterator: Value,
    next: Value,
    take: impl FnOnce(&mut Vm, ObjRef, u32) -> VmResult<u32>,
) -> VmResult<()> {
    if !is_native_value(vm, next, Native::ArrayIteratorNext) {
        return Ok(());
    }
    let Some(walk) = walk_of(vm, iterator, OVER_ARRAY)?.filter(|walk| walk.kind == 0) else {
        return Ok(());
    };
    let Some(source) = walk.target.as_object() else {
        return Ok(());
    };
    if walk.index >= f64::from(u32::MAX) {
        return Ok(());
    }
    let start = walk.index as u32;
    let count = take(vm, source, start)?;
    let index = Value::number(f64::from(start) + f64::from(count));
    vm.heap.set_slot_value(walk.iterator, 1, index)?;
    Ok(())
}

/// Appends the elements of a typed array of Numbers from `start` on to `values`. There are none if
/// `source` is something else.
fn read_typed_run(
    vm: &mut Vm,
    source: ObjRef,
    start: u32,
    values: &mut Vec<Value>,
) -> VmResult<u32> {
    // Reading a BigInt makes an object, which nothing would hold.
    let view = crate::typed_array::view(vm, source)?;
    let Some(view) = view.filter(|view| !view.element.is_bigint()) else {
        return Ok(0);
    };
    let start = start as usize;
    let count = view.length(vm)?.unwrap_or(0).saturating_sub(start);
    view.read_run(vm, start, count, values)?;
    Ok(count as u32)
}

/// The target of a Reflect method, which must be an object.
fn reflect_object(vm: &mut Vm, value: Value) -> VmResult<ObjRef> {
    value
        .as_object()
        .ok_or_else(|| vm.throw_error(ErrorKind::Type, "Reflect method called on non-object"))
}

/// Whether the built-in only calls another function with other arguments; see `Vm::forwarded`.
#[inline]
pub(crate) const fn forwards_call(id: u16) -> bool {
    id == Native::FunctionCall as u16
        || id == Native::FunctionApply as u16
        || id == Native::ReflectApply as u16
}

/// The arguments that `apply` and `Reflect.apply` take from the object `list`.
pub(crate) fn argument_list(vm: &mut Vm, list: Value) -> VmResult<Vec<Value>> {
    let object = list
        .as_object()
        .ok_or(Exn(&Failure::Internal("argument list object")))?;
    let record = *vm.heap.object(object)?;
    if record.kind == Kind::Array {
        // Without a hole, no read can run script.
        let length = vm.array_length_of(&record);
        let mut values = Vec::new();
        if vm.read_run(list, 0, u64::from(length), &mut values)? == u64::from(length) {
            return Ok(values);
        }
    }
    let length = array_like_length(vm, list)?;
    if length > vm.limits.max_stack_values {
        return Err(vm.throw_error(ErrorKind::Range, "Maximum call stack size exceeded"));
    }
    let mut values = Vec::new();
    values
        .try_reserve_exact(length)
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    let mut work = Work::new();
    for index in 0..length {
        work.add(vm, 1)?;
        values.push(vm.get_keyed(list, Value::number(index as f64))?);
    }
    work.finish(vm)?;
    Ok(values)
}

/// CreateListFromArrayLike for Reflect.apply and Reflect.construct.
fn reflect_list(vm: &mut Vm, value: Value) -> VmResult<Vec<Value>> {
    if value.as_object().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "CreateListFromArrayLike called on non-object",
        ));
    }
    read_all(vm, value)
}

/// Object.fromEntries over an array-like of [key, value] pairs.
/// Object.fromEntries: each entry of the iterable defines one property. An error from the entry
/// closes the iterator, but an error from the iterator itself does not.
fn object_from_entries(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let iterator = vm.get_iterator(arg(args, 0))?;
    let next_method = vm.iterator_next_method(iterator)?;
    let proto = Value::object(vm.realm.object_proto);
    let result = vm.heap.alloc_object(proto, Kind::Ordinary)?;
    vm.with_roots(&[iterator, next_method, Value::object(result)], |vm, at| {
        let mut work = Work::new();
        while let Some(entry) = vm.iterator_step(vm.native_roots[at], vm.native_roots[at + 1])? {
            work.add(vm, 1)?;
            let result = vm.native_roots[at + 2]
                .as_object()
                .ok_or(Exn(&Failure::Internal("entries")))?;
            if let Err(error) = add_entry(vm, result, entry) {
                return Err(vm.close_iterator_on_error(vm.native_roots[at], error));
            }
        }
        work.finish(vm)?;
        Ok(vm.native_roots[at + 2])
    })
}

/// Defines the property that one entry of Object.fromEntries names.
fn add_entry(vm: &mut Vm, result: ObjRef, entry: Value) -> VmResult<()> {
    if entry.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "Iterator value is not an entry object"));
    }
    let key = vm.get_by_key(entry, Key::Index(0))?;
    let value = vm.get_by_key(entry, Key::Index(1))?;
    let key = vm.property_key(key, true)?;
    if !vm.define_property(result, key, data_descriptor(value, ATTR_DEFAULT))? {
        return Err(vm.throw_error(ErrorKind::Type, "Cannot define property"));
    }
    Ok(())
}

/// Whether a code unit is JavaScript white space or a line terminator.
fn is_js_space(unit: u16) -> bool {
    matches!(
        unit,
        0x09 | 0x0A | 0x0B | 0x0C | 0x0D | 0x20 | 0xA0 | 0x1680 | 0x2000
            ..=0x200A | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000 | 0xFEFF
    )
}

/// The value of an ASCII digit or letter in a radix of up to 36, or a value no radix accepts.
fn digit_value(unit: u8) -> u32 {
    char::from(unit).to_digit(36).unwrap_or(u32::MAX)
}

/// The text after its white space, up to the first unit that is not ASCII.
fn ascii_start(text: &JsStr) -> std::borrow::Cow<'_, [u8]> {
    match text {
        JsStr::Latin1(bytes) => {
            let spaces = bytes.iter().take_while(|&&byte| is_js_space(byte.into()));
            let rest = &bytes[spaces.count()..];
            let end = rest.iter().position(|byte| !byte.is_ascii());
            rest[..end.unwrap_or(rest.len())].into()
        }
        JsStr::Utf16(units) => units
            .iter()
            .skip_while(|&&unit| is_js_space(unit))
            .map_while(|&unit| u8::try_from(unit).ok().filter(u8::is_ascii))
            .collect::<Vec<u8>>()
            .into(),
    }
}

/// Whether `text` has a minus sign, and what follows its sign.
fn split_sign(text: &[u8]) -> (bool, &[u8]) {
    match text {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        _ => (false, text),
    }
}

/// The number that ASCII decimal digits, and maybe a point and an exponent, stand for.
fn decimal_value(text: &[u8]) -> f64 {
    let text = core::str::from_utf8(text);
    text.ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(f64::NAN)
}

/// The global parseInt: the longest integer prefix of the string, in the given radix.
fn parse_int(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    // A number whose text is its digits has the value of these. The text of zero has no sign.
    if let (Some(number), true) = (arg(args, 0).as_number(), arg(args, 1).is_undefined()) {
        if let Some(integer) = crate::string::as_exact_integer(number) {
            return Ok(Value::number(integer as f64));
        }
    }
    let text = vm.coerce_js_string(arg(args, 0))?;
    let radix_arg = vm.coerce_number(arg(args, 1))?;
    let text = ascii_start(&text);
    let (negative, mut digits) = split_sign(&text);
    let mut radix = crate::string::to_int32(radix_arg);
    if radix != 0 && !(2..=36).contains(&radix) {
        return Ok(Value::number(f64::NAN));
    }
    if let (0 | 16, [b'0', b'x' | b'X', rest @ ..]) = (radix, digits) {
        digits = rest;
        radix = 16;
    }
    let radix = if radix == 0 { 10 } else { radix as u32 };
    let end = digits.iter().position(|&unit| digit_value(unit) >= radix);
    let digits = &digits[..end.unwrap_or(digits.len())];
    if digits.is_empty() {
        return Ok(Value::number(f64::NAN));
    }
    let value = if radix == 10 {
        decimal_value(digits)
    } else if radix.is_power_of_two() {
        let digits = digits.iter().map(|&unit| digit_value(unit));
        crate::string::power_radix_value(digits, radix)
    } else {
        digits.iter().fold(0.0, |value, &unit| {
            value * f64::from(radix) + f64::from(digit_value(unit))
        })
    };
    Ok(Value::number(if negative { -value } else { value }))
}

/// The global parseFloat: the longest decimal literal prefix of the string.
fn parse_float(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let text = vm.coerce_js_string(arg(args, 0))?;
    let text = ascii_start(&text);
    let (negative, rest) = split_sign(&text);
    let value = if rest.starts_with(b"Infinity") {
        f64::INFINITY
    } else {
        // No digits give no number.
        decimal_value(&rest[..crate::string::decimal_length(rest)])
    };
    Ok(Value::number(if negative { -value } else { value }))
}

/// String.prototype[Symbol.iterator]: an iterator over the code points of the string.
fn string_iterator(vm: &mut Vm, this: Value) -> VmResult<Value> {
    if this.is_nullish() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "String.prototype[Symbol.iterator] called on null or undefined",
        ));
    }
    let text = Value::string(flat_text(vm, this)?);
    let proto = vm.realm.string_iterator_proto;
    let iterator = vm.heap.alloc_object(Value::object(proto), Kind::Ordinary)?;
    vm.heap
        .add_property_with(iterator, names::ITER_TARGET, text, ATTR_WRITABLE)?;
    vm.heap.add_property_with(
        iterator,
        names::ITER_INDEX,
        Value::number(0.0),
        ATTR_WRITABLE,
    )?;
    Ok(Value::object(iterator))
}

/// The next code point of a string iterator: a surrogate pair is one step.
fn string_iterator_step(vm: &mut Vm, this: Value) -> VmResult<Option<Value>> {
    let Some(iterator) = this.as_object() else {
        return Err(vm.throw_error(ErrorKind::Type, "not a string iterator"));
    };
    let record = *vm.heap.object(iterator)?;
    // The text and the next index are its first two slots.
    let text = match vm.heap.own_slot(&record, names::ITER_TARGET) {
        Some(0) => vm.heap.slot_value(&record, 0)?.as_string(),
        _ => None,
    };
    let Some(text) = text else {
        return Err(vm.throw_error(ErrorKind::Type, "not a string iterator"));
    };
    let index = vm.heap.slot_value(&record, 1)?.as_number().unwrap_or(0.0) as usize;
    let text = vm.heap.flat(text)?;
    let Some(first) = text.unit(index) else {
        return Ok(None);
    };
    let second = text
        .unit(index + 1)
        .filter(|second| (0xD800..0xDC00).contains(&first) && (0xDC00..0xE000).contains(second));
    let next = index + 1 + usize::from(second.is_some());
    vm.heap
        .set_slot_value(iterator, 1, Value::number(next as f64))?;
    match second {
        Some(second) => vm.alloc_string_value(JsStr::from_units(&[first, second])),
        None => vm.unit_string(first),
    }
    .map(Some)
}

/// Object.groupBy: a null-prototype object with one own property per key, each an array of the
/// values that produced that key.
/// Error.isError: whether a value is an object that has error data.
fn is_error(vm: &mut Vm, value: Value) -> VmResult<bool> {
    let Some(object) = value.as_object() else {
        return Ok(false);
    };
    Ok(matches!(vm.heap.object(object)?.kind, Kind::Error { .. }))
}

/// Map.groupBy: the values grouped under the key that the callback gives each one, by SameValueZero.
fn map_group_by(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let items = arg(args, 0);
    let callback = arg(args, 1);
    if items.is_nullish() {
        return Err(vm.throw_error(ErrorKind::Type, "Map.groupBy called on null or undefined"));
    }
    if !vm.is_callable(callback) {
        return Err(vm.throw_error(ErrorKind::Type, "Map.groupBy callback is not a function"));
    }
    let map = crate::collections::construct(vm, &[], true, crate::collections::MAP)?;
    let iterator = vm.get_iterator(items)?;
    let next_method = vm.iterator_next_method(iterator)?;
    let roots = [iterator, next_method, callback, map, Value::UNDEFINED];
    vm.with_roots(&roots, |vm, at| {
        let mut work = Work::new();
        let mut index = 0.0;
        while let Some(key) = group_key(vm, at, index)? {
            work.add(vm, 1)?;
            let (map, value) = (vm.native_roots[at + 3], vm.native_roots[at + 4]);
            let group = crate::collections::get(
                vm,
                map,
                &[key],
                &[crate::collections::MAP],
                "Map.groupBy",
            )?;
            if group.is_undefined() {
                let array = array_of_values(vm, &[value])?;
                crate::collections::set(
                    vm,
                    map,
                    &[key, array],
                    &[crate::collections::MAP],
                    "Map.groupBy",
                )?;
            } else {
                let length = array_index_length(vm, group)?;
                create_data_index(vm, group, length, value)?;
            }
            index += 1.0;
        }
        work.finish(vm)?;
        Ok(vm.native_roots[at + 3])
    })
}

/// The key that the callback of a groupBy gives the next value of its iterator, or `None` at the
/// end. The roots from `at` are the iterator, its `next`, the callback, the result and the value.
fn group_key(vm: &mut Vm, at: usize, index: f64) -> VmResult<Option<Value>> {
    let (iterator, next) = (vm.native_roots[at], vm.native_roots[at + 1]);
    let Some(value) = vm.iterator_step(iterator, next)? else {
        return Ok(None);
    };
    vm.native_roots[at + 4] = value;
    let callback = vm.native_roots[at + 2];
    vm.call_unheld(callback, Value::UNDEFINED, &[value, Value::number(index)])
        .map(Some)
        .map_err(|error| close_with_error(vm, vm.native_roots[at], error))
}

fn object_group_by(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let items = arg(args, 0);
    let callback = arg(args, 1);
    if items.is_nullish() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Object.groupBy called on null or undefined",
        ));
    }
    if !vm.is_callable(callback) {
        return Err(vm.throw_error(ErrorKind::Type, "Object.groupBy callback is not a function"));
    }
    let result = vm.heap.alloc_object(Value::NULL, Kind::Ordinary)?;
    let iterator = vm.get_iterator(items)?;
    let next_method = vm.iterator_next_method(iterator)?;
    let roots = [
        iterator,
        next_method,
        callback,
        Value::object(result),
        Value::UNDEFINED,
    ];
    vm.with_roots(&roots, |vm, at| {
        let mut work = Work::new();
        let mut index = 0.0;
        while let Some(key) = group_key(vm, at, index)? {
            work.add(vm, 1)?;
            let key = vm
                .property_key(key, true)
                .map_err(|error| close_with_error(vm, vm.native_roots[at], error))?;
            let value = vm.native_roots[at + 4];
            let result = vm.native_roots[at + 3]
                .as_object()
                .ok_or(Exn(&Failure::Internal("groups")))?;
            let group = vm.get_by_key(Value::object(result), key)?;
            if group.is_undefined() {
                let array = array_of_values(vm, &[value])?;
                if !vm.define_property(result, key, data_descriptor(array, ATTR_DEFAULT))? {
                    return Err(vm.throw_error(ErrorKind::Type, "Cannot define property"));
                }
            } else {
                let length = array_index_length(vm, group)?;
                create_data_index(vm, group, length, value)?;
            }
            index += 1.0;
        }
        work.finish(vm)?;
        Ok(vm.native_roots[at + 3])
    })
}

/// String.raw: the raw strings of a template object, with each substitution placed between them.
fn string_raw(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let cooked = array_receiver(vm, arg(args, 0))?;
    let raw_name = vm.heap.intern_str("raw")?;
    let raw_value = vm.get_named_uncached(cooked, raw_name)?;
    let raw = array_receiver(vm, raw_value)?;
    let literal_count = array_like_length(vm, raw)?;
    let mut text = TextBuilder::new();
    let mut work = Work::new();
    for index in 0..literal_count {
        work.add(vm, 1)?;
        let key = vm.property_key(Value::number(index as f64), true)?;
        let literal = vm.get_by_key(raw, key)?;
        let literal = vm.coerce_js_string(literal)?;
        work.add(vm, literal.len())?;
        text.push(&literal).ok_or(Exn::OUT_OF_MEMORY)?;
        vm.check_text(&text)?;
        if index + 1 == literal_count {
            break;
        }
        if let Some(&substitution) = args.get(index + 1) {
            let substitution = vm.coerce_js_string(substitution)?;
            text.push(&substitution).ok_or(Exn::OUT_OF_MEMORY)?;
        }
    }
    work.finish(vm)?;
    vm.built_value(text)
}

/// String.prototype.normalize: the receiver and the form are converted before the form is checked.
fn string_normalize(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    if this.is_nullish() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "String.prototype.normalize called on null or undefined",
        ));
    }
    let text = vm.coerce_js_string(this)?;
    let mut units = Vec::new();
    text.push_units_to(&mut units);
    let name = if arg(args, 0).is_undefined() {
        String::from("NFC")
    } else {
        vm.coerce_js_string(arg(args, 0))?.to_rust_string()
    };
    let Some(form) = crate::normalization::Form::parse(&name) else {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "The normalization form should be one of NFC, NFD, NFKC, NFKD.",
        ));
    };
    // A unit becomes at most 18.
    vm.need(units.len().saturating_mul(108))?;
    let normalized = crate::normalization::normalize(&units, form);
    vm.units_value(&normalized)
}

/// Writes `values` into the result of flat or flatMap, in order.
fn store_values(vm: &mut Vm, result: &Output, values: &[Value]) -> VmResult<()> {
    for (index, &value) in values.iter().enumerate() {
        result.store(vm, index as u64, value)?;
    }
    Ok(())
}

/// Array.prototype.flat.
fn array_flat(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let object = array_receiver(vm, this)?;
    let depth = if arg(args, 0).is_undefined() {
        1.0
    } else {
        integer_arg(vm, args, 0)?
    };
    let length = array_index_length(vm, object)?;
    let result = species_array(vm, object, 0)?;
    let mut values = Vec::new();
    flatten_into(vm, &mut values, object, length, depth)?;
    store_values(vm, &result, &values)?;
    Ok(result.value())
}

/// Array.prototype.flatMap.
fn array_flat_map(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let object = array_receiver(vm, this)?;
    let mapper = callback_arg(vm, args)?;
    let length = array_index_length(vm, object)?;
    let result = species_array(vm, object, 0)?;
    let plain = matches!(result, Output::Plain(_));
    let roots = [object, mapper, arg(args, 1), result.value()];
    vm.with_roots(&roots, |vm, at| {
        let mut count = 0;
        let mut work = Work::new();
        let mut values = Vec::new();
        let mut rounds = array_rounds(step_none, at, length, false);
        let mut first = true;
        while next_element(&mut rounds, first, false) {
            first = false;
            work.add(vm, 1)?;
            let Some(element) = present_element(vm, vm.native_roots[at], rounds.index)? else {
                continue;
            };
            let mapped = call_back(vm, &mut rounds, &[element])?;
            values.clear();
            if is_array_value(vm, mapped)? {
                let inner = array_index_length(vm, mapped)?;
                flatten_into(vm, &mut values, mapped, inner, 0.0)?;
            } else {
                values.push(mapped);
            }
            for &value in &values {
                Output::from_root(vm, at + 3, plain).store(vm, count, value)?;
                count += 1;
            }
        }
        work.finish(vm)?;
        Ok(vm.native_roots[at + 3])
    })
}

/// The result of Array.from: `new this(...args)` when `this` is a constructor, which is how a
/// subclass receives it, and a plain array otherwise.
fn create_result(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    if vm.is_constructor(this) {
        return vm.construct_value(this, args);
    }
    Ok(Value::object(new_array(vm)?))
}

/// CreateDataPropertyOrThrow(target, index, value).
pub(crate) fn create_data_index(
    vm: &mut Vm,
    target: Value,
    index: u64,
    value: Value,
) -> VmResult<()> {
    let object = target
        .as_object()
        .ok_or(Exn(&Failure::Internal("array result object")))?;
    if vm.try_store_plain(target, Value::number(index as f64), value)? {
        return Ok(());
    }
    let key = vm.property_key(Value::number(index as f64), true)?;
    if vm.define_property(object, key, data_descriptor(value, ATTR_DEFAULT))? {
        return Ok(());
    }
    Err(vm.throw_error(ErrorKind::Type, "Cannot define array element"))
}

/// Array.from. A string yields its code points, and anything else yields the elements its
/// `length` describes. Each element is mapped when a mapper is given.
/// Math.sumPrecise: the exact sum of an iterable of numbers, rounded once. An entry that is not a
/// number is a TypeError, and it closes the iterator.
fn math_sum_precise(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let iterator = vm.get_iterator(arg(args, 0))?;
    let next_method = vm.iterator_next_method(iterator)?;
    let mut values = Vec::new();
    let mut work = Work::new();
    let mut count = 0usize;
    let (mut has_nan, mut positive_infinity, mut negative_infinity) = (false, false, false);
    let mut all_negative_zero = true;
    vm.with_roots(&[iterator, next_method], |vm, at| {
        while let Some(entry) = vm.iterator_step(vm.native_roots[at], vm.native_roots[at + 1])? {
            work.add(vm, 1)?;
            let Some(number) = entry.as_number() else {
                let error = vm.throw_error(ErrorKind::Type, "Math.sumPrecise requires numbers");
                return Err(vm.close_iterator_on_error(vm.native_roots[at], error));
            };
            count += 1;
            all_negative_zero &= number == 0.0 && number.is_sign_negative();
            if number.is_nan() {
                has_nan = true;
            } else if number == f64::INFINITY {
                positive_infinity = true;
            } else if number == f64::NEG_INFINITY {
                negative_infinity = true;
            } else {
                vm.push_within(&mut values, number)?;
            }
        }
        work.finish(vm)
    })?;
    if has_nan || (positive_infinity && negative_infinity) {
        return Ok(Value::number(f64::NAN));
    }
    if positive_infinity {
        return Ok(Value::number(f64::INFINITY));
    }
    if negative_infinity {
        return Ok(Value::number(f64::NEG_INFINITY));
    }
    if count == 0 || all_negative_zero {
        return Ok(Value::number(-0.0));
    }
    Ok(Value::number(crate::exact_sum::sum_finite(&values)))
}

/// Array.prototype.toLocaleString: each non-nullish element's own toLocaleString, joined by commas.
/// With Intl, it passes on its arguments.
fn array_to_locale_string(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let receiver = array_receiver(vm, this)?;
    let length = array_index_length(vm, receiver)?;
    let name = vm.heap.intern_str("toLocaleString")?;
    let heap_limit = vm.heap.stats().limit_bytes;
    let mut out = TextBuilder::new();
    for index in 0..length {
        vm.charge_native_work(1)?;
        if index > 0 {
            out.push_unit(u16::from(b',')).ok_or(Exn::OUT_OF_MEMORY)?;
            vm.check_text(&out)?;
        }
        let element = get_index(vm, receiver, index)?;
        if element.is_nullish() {
            continue;
        }
        let method = vm.get_named_uncached(element, name)?;
        if !vm.is_callable(method) {
            return Err(vm.throw_error(ErrorKind::Type, "toLocaleString is not a function"));
        }
        let text = if vm.realm.has_intl() {
            vm.call_value(method, element, &[arg(args, 0), arg(args, 1)])?
        } else {
            vm.call_value(method, element, &[])?
        };
        let text = vm.coerce_js_string(text)?;
        vm.charge_native_work(text.len() as u64)?;
        append_join_units(&mut out, &text, heap_limit)?;
    }
    vm.built_value(out)
}

/// Whether iterating a string with `method` as its @@iterator is the built-in iteration by code
/// points: `method` and %StringIteratorPrototype%.next are the original functions.
fn unmodified_string_iteration(vm: &mut Vm, method: Value) -> VmResult<bool> {
    if !is_native_value(vm, method, Native::StringIterator) {
        return Ok(false);
    }
    let proto = vm.realm.string_iterator_proto;
    let next = crate::heap::names::NEXT;
    let Some(slot) = vm.heap.get_own(proto, next)? else {
        return Ok(false);
    };
    Ok(is_native_value(vm, slot, Native::StringIteratorNext))
}

fn array_from(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let items = arg(args, 0);
    let mapper = arg(args, 1);
    let this_arg = arg(args, 2);
    if !mapper.is_undefined() && !vm.is_callable(mapper) {
        return Err(vm.throw_error(ErrorKind::Type, "mapper is not a function"));
    }
    // An object with a callable @@iterator is read through it, and only otherwise as array-like.
    let method = if items.is_nullish() {
        Value::UNDEFINED
    } else {
        vm.get_by_key(items, Key::Atom(names::ITERATOR))?
    };
    // A string with the original iterator is split into code points without running it.
    if items.as_string().is_some() && unmodified_string_iteration(vm, method)? {
        let target = create_result(vm, this, &[])?;
        let text = vm.coerce_js_string(items)?;
        let mut units = Vec::new();
        text.push_units_to(&mut units);
        return vm.with_roots(&[mapper, this_arg, target], |vm, at| {
            let mut count = 0;
            let mut index = 0;
            while index < units.len() {
                let pair = (0xD800..0xDC00).contains(&units[index])
                    && units
                        .get(index + 1)
                        .is_some_and(|&unit| (0xDC00..0xE000).contains(&unit));
                let width = if pair { 2 } else { 1 };
                let mut element =
                    vm.alloc_string_value(JsStr::from_units(&units[index..index + width]))?;
                if !vm.native_roots[at].is_undefined() {
                    let position = Value::number(count as f64);
                    let (mapper, this_arg) = (vm.native_roots[at], vm.native_roots[at + 1]);
                    element = vm.call_unheld(mapper, this_arg, &[element, position])?;
                }
                create_data_index(vm, vm.native_roots[at + 2], count, element)?;
                count += 1;
                index += width;
            }
            let target = vm.native_roots[at + 2];
            set_length(vm, target, count)?;
            Ok(target)
        });
    }
    if !method.is_nullish() {
        let target = create_result(vm, this, &[])?;
        let iterator = vm.iterator_from_method(items, method)?;
        let next_method = vm.iterator_next_method(iterator)?;
        let roots = [mapper, this_arg, target, iterator, next_method];
        return vm.with_roots(&roots, |vm, at| {
            let mut count = 0;
            let mut work = Work::new();
            while let Some(value) =
                vm.iterator_step(vm.native_roots[at + 3], vm.native_roots[at + 4])?
            {
                work.add(vm, 1)?;
                let (mapper, this_arg) = (vm.native_roots[at], vm.native_roots[at + 1]);
                let mapped = if mapper.is_undefined() {
                    Ok(value)
                } else {
                    vm.call_unheld(mapper, this_arg, &[value, Value::number(count as f64)])
                };
                let stored = mapped.and_then(|element| {
                    create_data_index(vm, vm.native_roots[at + 2], count, element)
                });
                if let Err(error) = stored {
                    return Err(vm.close_iterator_on_error(vm.native_roots[at + 3], error));
                }
                count += 1;
            }
            work.finish(vm)?;
            let target = vm.native_roots[at + 2];
            set_length(vm, target, count)?;
            Ok(target)
        });
    }
    let object = array_receiver(vm, items)?;
    let length = array_index_length(vm, object)?;
    let target = create_result(vm, this, &[Value::number(length as f64)])?;
    vm.with_roots(&[mapper, this_arg, target, object], |vm, at| {
        let mut work = Work::new();
        for index in 0..length {
            work.add(vm, 1)?;
            let mut element = get_index(vm, vm.native_roots[at + 3], index)?;
            let (mapper, this_arg) = (vm.native_roots[at], vm.native_roots[at + 1]);
            if !mapper.is_undefined() {
                let position = Value::number(index as f64);
                element = vm.call_unheld(mapper, this_arg, &[element, position])?;
            }
            create_data_index(vm, vm.native_roots[at + 2], index, element)?;
        }
        work.finish(vm)?;
        let target = vm.native_roots[at + 2];
        set_length(vm, target, length)?;
        Ok(target)
    })
}

/// Array.prototype.sort. Holes are removed, undefined values go after the other values, and the
/// sort is stable. The comparator may run script and throw, so the sort is a merge sort.
fn array_sort(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let comparator = arg(args, 0);
    if !comparator.is_undefined() && !vm.is_callable(comparator) {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "The comparison function must be either a function or undefined",
        ));
    }
    let mut object = array_receiver(vm, this)?;
    let length = array_index_length(vm, object)?;
    if length <= 1 {
        return Ok(object);
    }
    let mut values = Vec::new();
    let mut work = Work::new();
    for index in 0..length {
        work.add(vm, 1)?;
        if let Some(value) = present_element(vm, object, index)? {
            vm.push_within(&mut values, value)?;
        }
    }
    work.finish(vm)?;
    let sorted = sorted_values(vm, values, comparator, &mut object)?;
    for (index, &value) in sorted.iter().enumerate() {
        vm.tick()?;
        set_index(vm, object, index as u64, value)?;
    }
    for index in sorted.len() as u64..length {
        vm.tick()?;
        delete_index(vm, object, index)?;
    }
    Ok(object)
}

/// A stable bottom-up merge sort of the numbers below a count, which asks for each comparison.
pub(crate) struct Merge {
    /// The numbers in the order so far. When there is no further pair, it is the result.
    pub(crate) order: Vec<u32>,
    buffer: Vec<u32>,
    /// The length of the runs that are in order.
    width: usize,
    /// The rest of the two runs being merged, and the place of the next number in `buffer`.
    left: usize,
    middle: usize,
    right: usize,
    end: usize,
    out: usize,
    /// Whether the last pair has no decision yet.
    pub(crate) open: bool,
    /// Whether that pair is where the two runs meet, which tells if they are in order as they are.
    meeting: bool,
}

/// The shortest runs for which that is asked. It costs a comparison for each two runs, and saves
/// most of them when the values were nearly in order.
const MEETING_WIDTH: usize = 8;

impl Merge {
    pub(crate) fn new(count: usize) -> Self {
        let order: Vec<u32> = (0..count as u32).collect();
        let mut merge = Self {
            buffer: order.clone(),
            order,
            width: 1,
            left: 0,
            middle: 0,
            right: 0,
            end: 0,
            out: 0,
            open: false,
            meeting: false,
        };
        if count > 1 {
            merge.start(0);
        }
        merge
    }

    fn start(&mut self, start: usize) {
        let count = self.order.len();
        self.left = start;
        self.out = start;
        self.middle = (start + self.width).min(count);
        self.right = self.middle;
        self.end = (start + 2 * self.width).min(count);
        self.meeting = self.width >= MEETING_WIDTH && self.middle < self.end;
    }

    /// The next two places to compare, or `None` when all are in order.
    pub(crate) fn next_pair(&mut self) -> Option<(usize, usize)> {
        let count = self.order.len();
        while self.width < count {
            if self.left < self.middle && self.right < self.end {
                self.open = true;
                let left = if self.meeting {
                    self.middle - 1
                } else {
                    self.left
                };
                let (left, right) = (self.order[left], self.order[self.right]);
                return Some((left as usize, right as usize));
            }
            // One of the two is empty, and the other follows as it is.
            let rest = self.out + self.middle - self.left;
            self.buffer[self.out..rest].copy_from_slice(&self.order[self.left..self.middle]);
            self.buffer[rest..self.end].copy_from_slice(&self.order[self.right..self.end]);
            if self.end < count {
                self.start(self.end);
            } else {
                std::mem::swap(&mut self.order, &mut self.buffer);
                self.width *= 2;
                self.start(0);
            }
        }
        None
    }

    /// Says whether the first of the last pair must come after the second.
    pub(crate) fn decide(&mut self, after: bool) {
        self.open = false;
        if core::mem::take(&mut self.meeting) {
            if !after {
                // The left run has nothing left to compare.
                let count = self.middle - self.left;
                self.buffer[self.out..self.out + count]
                    .copy_from_slice(&self.order[self.left..self.middle]);
                self.out += count;
                self.left = self.middle;
            }
            return;
        }
        let taken = if after {
            &mut self.right
        } else {
            &mut self.left
        };
        self.buffer[self.out] = self.order[*taken];
        *taken += 1;
        self.out += 1;
    }
}

fn step_sort(vm: &mut Vm, rounds: &mut Rounds, verdict: Value, args: &mut [Value; 4]) -> usize {
    let (Some(verdict), Some(merge)) = (verdict.as_number(), vm.merges.last_mut()) else {
        return 0;
    };
    merge.decide(verdict > 0.0);
    let Some((left, right)) = merge.next_pair() else {
        return 0;
    };
    rounds.left = rounds.left.wrapping_sub(1);
    args[0] = vm.native_roots[rounds.at + left];
    args[1] = vm.native_roots[rounds.at + right];
    2
}

/// Completes `merge` for the values that are the roots from `at` with the comparator that is the
/// root `comparator`.
pub(crate) fn sort_roots(
    vm: &mut Vm,
    merge: Merge,
    at: usize,
    comparator: usize,
) -> VmResult<Merge> {
    let place = vm.merges.len();
    vm.merges.push(merge);
    let mut rounds = Rounds::new(step_sort, at, comparator, None);
    let result = (|| -> VmResult<()> {
        while let Some((left, right)) = vm.merges[place].next_pair() {
            let pair = [vm.native_roots[at + left], vm.native_roots[at + right]];
            let verdict = vm.call_rounds(&mut rounds, &pair)?;
            // The last round may have decided already.
            if vm.merges[place].open {
                let after = vm.coerce_number(verdict)? > 0.0;
                vm.merges[place].decide(after);
            }
        }
        Ok(())
    })();
    let merge = vm.merges.pop();
    result?;
    merge.ok_or(Exn(&Failure::Internal("sort")))
}

/// Array.prototype.copyWithin.
fn array_copy_within(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let object = array_receiver(vm, this)?;
    let length = array_index_length(vm, object)? as usize;
    let target = relative_index(number_arg(vm, args, 0)?, length);
    let from = relative_index(number_arg(vm, args, 1)?, length);
    let end = if arg(args, 2).is_undefined() {
        length
    } else {
        relative_index(number_arg(vm, args, 2)?, length)
    };
    let count = end.saturating_sub(from).min(length - target);
    // Copy backwards when the ranges overlap with the target after the source.
    let backward = from < target && target < from + count;
    if vm.try_copy_elements(object, from, target, count)? {
        return Ok(object);
    }
    let mut work = Work::new();
    for step in 0..count {
        work.add(vm, 1)?;
        let offset = if backward { count - 1 - step } else { step };
        let source = (from + offset) as u64;
        let destination = (target + offset) as u64;
        match present_element(vm, object, source)? {
            Some(value) => set_index(vm, object, destination, value)?,
            None => delete_index(vm, object, destination)?,
        }
    }
    work.finish(vm)?;
    Ok(object)
}

/// The string value of an own key, as script code sees the property name.
fn key_string_value(vm: &mut Vm, key: Key) -> VmResult<Value> {
    match key {
        Key::Index(index) => vm.alloc_string_value(JsStr::from_number(f64::from(index))),
        Key::Atom(atom) => vm.name_value(atom),
        Key::Absent => Err(Exn(&Failure::Internal("absent own key"))),
    }
}

/// An own key as a value: a symbol for a symbol atom, and the key's string otherwise.
pub(crate) fn key_value(vm: &mut Vm, key: Key) -> VmResult<Value> {
    if let Key::Atom(atom) = key {
        if vm.heap.atoms.is_public_symbol(atom) {
            return Ok(Value::symbol(atom.0));
        }
    }
    key_string_value(vm, key)
}

/// The atom that names an own key.
fn key_atom(vm: &mut Vm, key: Key) -> VmResult<Atom> {
    match key {
        Key::Atom(atom) => Ok(atom),
        Key::Index(index) => vm
            .index_atom(index, true)?
            .ok_or(Exn(&Failure::Internal("index atom"))),
        Key::Absent => Err(Exn(&Failure::Internal("absent own key"))),
    }
}

/// The value of an own key of `source`, read with [[Get]].
fn get_own_key_value(vm: &mut Vm, source: Value, key: Key) -> VmResult<Value> {
    match key {
        Key::Index(index) => get_index(vm, source, u64::from(index)),
        Key::Atom(atom) => vm.get_named_uncached(source, atom),
        Key::Absent => Ok(Value::UNDEFINED),
    }
}

/// ObjectDefineProperties: every enumerable own property of `props` is a descriptor. All of
/// them are read before any is applied.
fn define_properties(vm: &mut Vm, target: ObjRef, props: Value) -> VmResult<()> {
    if props.is_nullish() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Cannot convert undefined or null to object",
        ));
    }
    let Some(source) = props.as_object() else {
        // A string's characters are primitive, so they cannot be descriptors.
        if let Some(string) = props.as_string() {
            if vm.heap.string_len(string)? > 0 {
                return Err(
                    vm.throw_error(ErrorKind::Type, "Property description must be an object")
                );
            }
        }
        return Ok(());
    };
    let mut pending: Vec<(Key, PropertyDescriptor)> = Vec::new();
    for key in vm.own_keys(source)? {
        vm.tick()?;
        let enumerable =
            own_descriptor(vm, source, key)?.is_some_and(|desc| desc.enumerable == Some(true));
        if !enumerable {
            continue;
        }
        let attributes = get_own_key_value(vm, props, key)?;
        if attributes.as_object().is_none() {
            return Err(vm.throw_error(ErrorKind::Type, "Property description must be an object"));
        }
        let desc = to_property_descriptor(vm, attributes)?;
        // A name such as "0" is an array index, whichever form the source stored it in.
        let name = key_value(vm, key)?;
        let key = vm.property_key(name, true)?;
        pending.try_reserve(1).map_err(|_| Exn::OUT_OF_MEMORY)?;
        pending.push((key, desc));
    }
    for (key, desc) in pending {
        vm.tick()?;
        if !vm.define_property(target, key, desc)? {
            return Err(vm.throw_error(ErrorKind::Type, "Cannot redefine property"));
        }
    }
    Ok(())
}

/// Object.values and Object.entries: the enumerable own values, or `[key, value]` pairs.
fn enumerable_pairs(vm: &mut Vm, subject: Value, entries: bool) -> VmResult<Value> {
    if subject.is_nullish() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Cannot convert undefined or null to object",
        ));
    }
    let source = to_object_value(vm, subject)?;
    let source_object = source
        .as_object()
        .ok_or(Exn(&Failure::Internal("enumerable source")))?;
    let array = new_array(vm)?;
    let mut count = 0u32;
    for key in vm.own_keys(source_object)? {
        vm.tick()?;
        if is_symbol_key(vm, key) {
            continue;
        }
        let enumerable = own_descriptor(vm, source_object, key)?
            .is_some_and(|desc| desc.enumerable == Some(true));
        if !enumerable {
            continue;
        }
        let value = get_own_key_value(vm, source, key)?;
        let item = if entries {
            let name = key_string_value(vm, key)?;
            let pair = new_array(vm)?;
            store_element(vm, pair, 0, name)?;
            store_element(vm, pair, 1, value)?;
            Value::object(pair)
        } else {
            value
        };
        store_element(vm, array, count, item)?;
        count += 1;
    }
    Ok(Value::object(array))
}

/// Whether `key` names a symbol, which the string-keyed listings skip.
fn is_symbol_key(vm: &Vm, key: Key) -> bool {
    matches!(key, Key::Atom(atom) if vm.heap.atoms.is_symbol(atom))
}

/// A data descriptor for a property whose attribute bits are `attrs`.
pub(crate) fn data_descriptor(value: Value, attrs: u8) -> PropertyDescriptor {
    PropertyDescriptor {
        value: Some(value),
        writable: Some(attrs & ATTR_WRITABLE != 0),
        enumerable: Some(attrs & ATTR_ENUMERABLE != 0),
        configurable: Some(attrs & ATTR_CONFIGURABLE != 0),
        ..PropertyDescriptor::default()
    }
}

/// [[GetOwnProperty]] as a complete descriptor, or `None` when the property is absent.
/// An order-preserving, allocation-free comparison key for exclusion lookups.
/// Distinct Key variants always have distinct ranks; equality is unchanged.
#[inline]
pub(crate) fn key_sort_key(key: Key) -> u64 {
    match key {
        Key::Atom(atom) => u64::from(atom.0),
        Key::Index(index) => (1_u64 << 32) | u64::from(index),
        Key::Absent => 2_u64 << 32,
    }
}

/// CopyDataProperties: copies the own enumerable properties of `source` onto `target` as data
/// properties, leaving out the keys in `excluded`. A nullish source copies nothing.
pub(crate) fn copy_data_properties(
    vm: &mut Vm,
    target: ObjRef,
    source: Value,
    excluded: &[Key],
    excluded_sorted: bool,
) -> VmResult<()> {
    if source.is_nullish() {
        return Ok(());
    }
    let from = to_object_value(vm, source)?
        .as_object()
        .ok_or(Exn(&Failure::Internal("copy source")))?;
    debug_assert!(
        !excluded_sorted
            || excluded
                .windows(2)
                .all(|pair| key_sort_key(pair[0]) <= key_sort_key(pair[1])),
        "sorted exclusion list contract"
    );
    for key in vm.own_keys(from)? {
        vm.tick()?;
        let is_excluded = if excluded_sorted {
            excluded
                .binary_search_by_key(&key_sort_key(key), |&item| key_sort_key(item))
                .is_ok()
        } else {
            excluded.contains(&key)
        };
        if is_excluded {
            continue;
        }
        let Some(desc) = own_descriptor(vm, from, key)? else {
            continue;
        };
        if desc.enumerable != Some(true) {
            continue;
        }
        let value = vm.get_by_key(Value::object(from), key)?;
        let defined = vm.define_property(
            target,
            key,
            PropertyDescriptor {
                value: Some(value),
                writable: Some(true),
                enumerable: Some(true),
                configurable: Some(true),
                ..PropertyDescriptor::default()
            },
        )?;
        if !defined {
            return Err(vm.throw_error(ErrorKind::Type, "Cannot define property"));
        }
    }
    Ok(())
}

pub(crate) fn own_descriptor(
    vm: &mut Vm,
    target: ObjRef,
    key: Key,
) -> VmResult<Option<PropertyDescriptor>> {
    if let Some(desc) = crate::typed_array::own_descriptor_key(vm, target, key)? {
        return Ok(desc);
    }
    if matches!(
        vm.heap.object(target)?.kind,
        Kind::Proxy { .. } | Kind::ModuleNamespace(_)
    ) {
        return crate::proxy::get_own_property(vm, target, key);
    }
    let record = *vm.heap.object(target)?;
    match key {
        Key::Absent => Ok(None),
        Key::Index(index) => {
            if let Some(value) = vm.heap.element(&record, index)? {
                return Ok(Some(data_descriptor(value, ATTR_DEFAULT)));
            }
            if let Some(unit) = vm.string_wrapper_unit(&record, index)? {
                let value = vm.unit_string(unit)?;
                return Ok(Some(data_descriptor(value, ATTR_ENUMERABLE)));
            }
            match vm.index_atom(index, false)? {
                Some(atom) => {
                    let mut desc = own_descriptor(vm, target, Key::Atom(atom))?;
                    if let Some(ref mut data) = desc {
                        if !data.is_accessor() {
                            if let Some((env, slot)) = vm.heap.mapped_argument(&record, index)? {
                                data.value = Some(vm.heap.env_get(env, slot)?);
                            }
                        }
                    }
                    Ok(desc)
                }
                None => Ok(None),
            }
        }
        Key::Atom(atom) => {
            if atom == names::LENGTH && record.kind == Kind::Array {
                let length = f64::from(vm.array_length_of(&record));
                let attrs = if vm.array_length_writable(&record) {
                    ATTR_WRITABLE
                } else {
                    0
                };
                return Ok(Some(data_descriptor(Value::number(length), attrs)));
            }
            let Some((slot, attrs)) = vm.heap.own_property(&record, atom) else {
                // A function's `prototype` is created on first use, so it is materialized here.
                if vm.special_own(target, atom)?.is_some() {
                    return own_descriptor(vm, target, key);
                }
                return Ok(None);
            };
            let value = vm.own_value(target, &record, slot, atom)?;
            if attrs & ATTR_ACCESSOR != 0 {
                let (get, set) = vm.accessor_functions(value)?;
                return Ok(Some(PropertyDescriptor {
                    get: Some(get.unwrap_or(Value::UNDEFINED)),
                    set: Some(set.unwrap_or(Value::UNDEFINED)),
                    enumerable: Some(attrs & ATTR_ENUMERABLE != 0),
                    configurable: Some(attrs & ATTR_CONFIGURABLE != 0),
                    ..PropertyDescriptor::default()
                }));
            }
            Ok(Some(data_descriptor(value, attrs)))
        }
    }
}

/// FromPropertyDescriptor: a fresh object holding only the fields the descriptor names.
pub(crate) fn descriptor_object(vm: &mut Vm, desc: PropertyDescriptor) -> VmResult<Value> {
    let proto = Value::object(vm.realm.object_proto);
    let object = vm.heap.alloc_object(proto, Kind::Ordinary)?;
    if let Some(value) = desc.value {
        put_field(vm, object, "value", value)?;
    }
    if let Some(writable) = desc.writable {
        put_field(vm, object, "writable", Value::bool(writable))?;
    }
    if let Some(get) = desc.get {
        put_field(vm, object, "get", get)?;
    }
    if let Some(set) = desc.set {
        put_field(vm, object, "set", set)?;
    }
    if let Some(enumerable) = desc.enumerable {
        put_field(vm, object, "enumerable", Value::bool(enumerable))?;
    }
    if let Some(configurable) = desc.configurable {
        put_field(vm, object, "configurable", Value::bool(configurable))?;
    }
    Ok(Value::object(object))
}

fn put_field(vm: &mut Vm, object: ObjRef, name: &str, value: Value) -> VmResult<()> {
    let atom = vm.heap.intern_str(name)?;
    vm.heap.add_property(object, atom, value)?;
    Ok(())
}

/// ToPropertyDescriptor for an object argument, reading the fields in specification order.
pub(crate) fn to_property_descriptor(
    vm: &mut Vm,
    attributes: Value,
) -> VmResult<PropertyDescriptor> {
    let mut desc = PropertyDescriptor::default();
    if let Some(value) = descriptor_field(vm, attributes, "enumerable")? {
        desc.enumerable = Some(vm.to_boolean(value)?);
    }
    if let Some(value) = descriptor_field(vm, attributes, "configurable")? {
        desc.configurable = Some(vm.to_boolean(value)?);
    }
    if let Some(value) = descriptor_field(vm, attributes, "value")? {
        desc.value = Some(value);
    }
    if let Some(value) = descriptor_field(vm, attributes, "writable")? {
        desc.writable = Some(vm.to_boolean(value)?);
    }
    if let Some(value) = descriptor_field(vm, attributes, "get")? {
        if !value.is_undefined() && !vm.is_callable(value) {
            return Err(vm.throw_error(ErrorKind::Type, "Getter must be a function"));
        }
        desc.get = Some(value);
    }
    if let Some(value) = descriptor_field(vm, attributes, "set")? {
        if !value.is_undefined() && !vm.is_callable(value) {
            return Err(vm.throw_error(ErrorKind::Type, "Setter must be a function"));
        }
        desc.set = Some(value);
    }
    if desc.is_accessor() && desc.is_data() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Invalid property descriptor. Cannot both specify accessors and a value or writable attribute",
        ));
    }
    Ok(desc)
}

/// Reads one descriptor field when the object has it, including through its prototype chain.
fn descriptor_field(vm: &mut Vm, attributes: Value, name: &'static str) -> VmResult<Option<Value>> {
    let key = vm.intern_value(name)?;
    if vm.has_property_op(key, attributes)?.as_bool() != Some(true) {
        return Ok(None);
    }
    vm.get_keyed(attributes, key).map(Some)
}

fn push_key_text(vm: &mut Vm, array: ObjRef, count: &mut u32, text: &str) -> VmResult<()> {
    let value = vm.text_value(text)?;
    store_element(vm, array, *count, value)?;
    *count += 1;
    Ok(())
}

/// Object.keys and Object.getOwnPropertyNames: the own string keys of `subject` in order.
fn own_keys_array(vm: &mut Vm, subject: Value, enumerable_only: bool) -> VmResult<Value> {
    if subject.is_nullish() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Cannot convert undefined or null to object",
        ));
    }
    let array = new_array(vm)?;
    let mut count = 0u32;
    if let Some(target) = subject.as_object() {
        for key in vm.own_keys(target)? {
            vm.tick()?;
            if is_symbol_key(vm, key) {
                continue;
            }
            if enumerable_only {
                let enumerable = own_descriptor(vm, target, key)?
                    .is_some_and(|desc| desc.enumerable == Some(true));
                if !enumerable {
                    continue;
                }
            }
            let value = key_string_value(vm, key)?;
            store_element(vm, array, count, value)?;
            count += 1;
        }
    } else if let Some(string) = subject.as_string() {
        let length = vm.heap.string_len(string)?;
        for index in 0..length {
            vm.tick()?;
            push_key_text(vm, array, &mut count, &index.to_string())?;
        }
        if !enumerable_only {
            push_key_text(vm, array, &mut count, "length")?;
        }
    }
    Ok(Value::object(array))
}

/// Math.atanh computed on |x| and given x's sign, so `log1p` never takes an argument near -1,
/// which would lose the precision of an `x` near -1 (the method of fdlibm's `atanh`).
fn atanh(x: f64) -> f64 {
    let a = x.abs();
    let t = if a < 0.5 {
        let twice = a + a;
        0.5 * (twice + twice * a / (1.0 - a)).ln_1p()
    } else {
        0.5 * ((a + a) / (1.0 - a)).ln_1p()
    };
    t.copysign(x)
}

/// ToObject for a native that takes any value: a primitive gets a wrapper object, and null or
/// undefined is a TypeError.
pub(crate) fn to_object_value(vm: &mut Vm, value: Value) -> VmResult<Value> {
    if value.is_nullish() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Cannot convert undefined or null to object",
        ));
    }
    if value.as_object().is_some() {
        return Ok(value);
    }
    let proto = vm.primitive_proto(value, None)?;
    Ok(Value::object(vm.wrap_primitive(proto, value)?))
}

/// ToObject(this) for the generic Array methods, which accept any receiver. A primitive gets a
/// wrapper object, and null or undefined is a TypeError.
pub(crate) fn array_receiver(vm: &mut Vm, this: Value) -> VmResult<Value> {
    if this.is_nullish() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Array.prototype method called on null or undefined",
        ));
    }
    if this.as_object().is_some() {
        return Ok(this);
    }
    let proto = vm.primitive_proto(this, None)?;
    Ok(Value::object(vm.wrap_primitive(proto, this)?))
}

/// Set(O, index, value, true) for the generic Array methods.
fn set_index(vm: &mut Vm, target: Value, index: u64, value: Value) -> VmResult<()> {
    vm.set_keyed_throwing(target, Value::number(index as f64), value)
}

/// DeletePropertyOrThrow(O, index) for the generic Array methods.
fn delete_index(vm: &mut Vm, target: Value, index: u64) -> VmResult<()> {
    if vm.delete_property(target, Value::number(index as f64))? {
        return Ok(());
    }
    Err(vm.throw_error(ErrorKind::Type, "Cannot delete array element"))
}

/// CreateDataPropertyOrThrow for an index of a new plain array. The element store takes an index
/// it can address, and a larger index is defined as a named property.
fn store_index(vm: &mut Vm, array: ObjRef, index: u64, value: Value) -> VmResult<()> {
    match u32::try_from(index) {
        Ok(element) if element < u32::MAX => store_element(vm, array, element, value),
        _ => create_data_index(vm, Value::object(array), index, value),
    }
}

/// Set(O, "length", length, true) for the generic Array methods.
pub(crate) fn set_length(vm: &mut Vm, target: Value, length: u64) -> VmResult<()> {
    if length_is_read_only(vm, target)? {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Cannot assign to read only property 'length' of object",
        ));
    }
    vm.set_named_throwing(target, names::LENGTH, Value::number(length as f64))
}

/// The largest length an array-like object can have, 2^53 - 1.
const MAX_SAFE_INTEGER_LENGTH: u64 = 9_007_199_254_740_991;

/// The length of `object` before `added` elements are appended. The result must stay within the
/// safe integer range, which is a TypeError.
fn length_before_append(vm: &mut Vm, object: Value, added: usize) -> VmResult<u64> {
    let length = array_like_length(vm, object)? as u64;
    if length.saturating_add(added as u64) > MAX_SAFE_INTEGER_LENGTH {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Array length exceeds the safe integer limit",
        ));
    }
    Ok(length)
}

/// Whether assigning `length` on `target` fails: an Array with a read-only length, or any object
/// whose own `length` is not writable.
fn length_is_read_only(vm: &mut Vm, target: Value) -> VmResult<bool> {
    let Some(object) = target.as_object() else {
        return Ok(false);
    };
    let record = *vm.heap.object(object)?;
    if record.kind == Kind::Array {
        return Ok(!vm.array_length_writable(&record));
    }
    // A function's own `length` is non-writable. Functions do not store it yet, so this assumes
    // the default attributes.
    if matches!(
        record.kind,
        Kind::Closure { .. } | Kind::Native(..) | Kind::Bound { .. } | Kind::Wrapped { .. }
    ) {
        return Ok(true);
    }
    Ok(vm
        .heap
        .own_property(&record, names::LENGTH)
        .is_some_and(|(_, attrs)| attrs & (ATTR_ACCESSOR | ATTR_WRITABLE) == 0))
}

fn relative_index(relative: f64, length: usize) -> usize {
    let length_f = length as f64;
    // ToIntegerOrInfinity truncates first, so a fraction above -1 counts as zero.
    let relative = relative.trunc();
    let index = if relative.is_nan() {
        0.0
    } else if relative < 0.0 {
        (length_f + relative).max(0.0)
    } else {
        relative.min(length_f)
    };
    index as usize
}

/// ToIntegerOrInfinity clamped to [0, length] for String search positions.
fn string_position(position: f64, length: usize) -> usize {
    if position.is_nan() || position <= 0.0 {
        0
    } else {
        position.trunc().min(length as f64) as usize
    }
}

fn code_units_match(haystack: &JsStr, needle: &JsStr, offset: usize) -> bool {
    (0..needle.len()).all(|index| haystack.unit(offset + index) == needle.unit(index))
}

/// LengthOfArrayLike for staged indexed operations. The VM's property-key helper supports
/// numeric and named keys; length is clamped to the ECMAScript safe-integer range.
pub(crate) fn array_like_length(vm: &mut Vm, receiver: Value) -> VmResult<usize> {
    if receiver.is_nullish() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Cannot convert null or undefined to object",
        ));
    }
    if let Some(object) = receiver.as_object() {
        let record = *vm.heap.object(object)?;
        // An ordinary Array has a non-configurable own data `length`.
        // Reading its internal length is observationally identical to Get,
        // even when its prototype has getters or indexed properties. Proxies
        // and generic array-like objects retain their observable Get path.
        if record.kind == Kind::Array {
            return Ok(vm.array_length_of(&record) as usize);
        }
    }
    let raw_length = vm.get_named_uncached(receiver, names::LENGTH)?;
    let number = vm.coerce_number(raw_length)?;
    let length = if number.is_nan() || number <= 0.0 {
        0.0
    } else {
        number.floor().min(9_007_199_254_740_991.0)
    };
    Ok(length as usize)
}

/// An error object of `proto`, with `message` when it is given, and a `cause` when the options
/// object has one, as the `cause` option of the constructors requires.
/// The `length` of a bound function: the target's own numeric length, less the bound arguments and
/// at least zero. A target without an own numeric length gives zero.
pub(crate) fn bound_length(vm: &mut Vm, target: Value, bound_count: usize) -> VmResult<Value> {
    let Some(object) = target.as_object() else {
        return Ok(Value::number(0.0));
    };
    // HasOwnProperty, which asks a proxy target's getOwnPropertyDescriptor trap.
    if !vm.has_own(object, Key::Atom(names::LENGTH))? {
        return Ok(Value::number(0.0));
    }
    let Some(length) = vm.get_named_uncached(target, names::LENGTH)?.as_number() else {
        return Ok(Value::number(0.0));
    };
    if length == f64::INFINITY {
        return Ok(Value::number(f64::INFINITY));
    }
    if length == f64::NEG_INFINITY {
        return Ok(Value::number(0.0));
    }
    let integer = crate::string::to_integer(length);
    let remaining = integer - bound_count as f64;
    Ok(Value::number(if remaining > 0.0 { remaining } else { 0.0 }))
}

/// The `name` of a bound function: "bound " followed by the target's name, which counts as empty
/// when the target's name is not a string.
fn bound_name(vm: &mut Vm, target: Value) -> VmResult<Value> {
    let name = vm.get_named_uncached(target, names::NAME)?;
    let prefix = vm.alloc_string_value(JsStr::from_str_lossless("bound "))?;
    match (prefix.as_string(), name.as_string()) {
        // Joined as in `+`, so that a chain of bound functions shares the text of its names.
        (Some(prefix), Some(name)) => vm.join(prefix, name),
        _ => Ok(prefix),
    }
}

/// The getter of `Error.prototype.stack`, which gives undefined for what is not an error itself.
fn error_stack_get(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let Some(object) = this.as_object() else {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Error.prototype.stack getter called on a non-object",
        ));
    };
    vm.stack_of(object)
}

/// SetterThatIgnoresPrototypeProperties: an own property takes precedence over
/// the inherited accessor, and Proxy traps must observe [[GetOwnProperty]]
/// before [[DefineOwnProperty]] or [[Set]].
fn error_stack_set(vm: &mut Vm, this: Value, value: Value) -> VmResult<Value> {
    let Some(object) = this.as_object() else {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Error.prototype.stack setter called on a non-object",
        ));
    };
    if value.as_string().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "Error.stack must be a string"));
    }
    if object == vm.realm.error_proto {
        return Err(vm.throw_error(ErrorKind::Type, "Cannot set stack on Error.prototype"));
    }
    let key = Key::Atom(vm.heap.intern_str("stack")?);
    let success = if own_descriptor(vm, object, key)?.is_some() {
        vm.set_with_receiver(object, key, value, this)?
    } else {
        vm.define_property(object, key, data_descriptor(value, ATTR_DEFAULT))?
    };
    if !success {
        return Err(vm.throw_error(ErrorKind::Type, "Cannot assign Error.stack"));
    }
    Ok(Value::UNDEFINED)
}

pub(crate) fn create_error(
    vm: &mut Vm,
    proto: ObjRef,
    message: Value,
    options: Value,
) -> VmResult<Value> {
    // OrdinaryCreateFromConstructor observes newTarget.prototype before
    // converting the message or reading options.
    let prototype = if vm.native_new_target.is_undefined() {
        proto
    } else {
        let new_target = vm.native_new_target;
        let candidate = vm.get_named_uncached(new_target, names::PROTOTYPE)?;
        match candidate.as_object() {
            Some(prototype) => prototype,
            None => vm.intrinsic_in_realm_of(new_target, proto)?,
        }
    };
    create_error_with_prototype(vm, prototype, message, options)
}

/// Constructs with an already resolved prototype (e.g. SuppressedError).
/// Root both the prototype and the new instance across user coercions.
pub(crate) fn create_error_with_prototype(
    vm: &mut Vm,
    proto: ObjRef,
    message: Value,
    options: Value,
) -> VmResult<Value> {
    let base = vm.native_roots.len();
    vm.native_roots
        .try_reserve(1)
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    vm.native_roots.push(Value::object(proto));
    let result = (|| -> VmResult<Value> {
        let error = vm
            .heap
            .alloc_object(vm.native_roots[base], Kind::NEW_ERROR)?;
        vm.native_roots[base] = Value::object(error);
        if !message.is_undefined() {
            let text = vm.coerce_string_value(message)?;
            let error = vm.native_roots[base].as_object().unwrap();
            vm.heap.add_property_with(
                error,
                names::MESSAGE,
                text,
                ATTR_WRITABLE | ATTR_CONFIGURABLE,
            )?;
        }
        if let Some(options) = options.as_object() {
            let cause = vm.heap.intern_str("cause")?;
            if vm.has_in_chain(options, Key::Atom(cause))? {
                let value = vm.get_named_uncached(Value::object(options), cause)?;
                let error = vm.native_roots[base].as_object().unwrap();
                vm.heap.add_property_with(
                    error,
                    cause,
                    value,
                    ATTR_WRITABLE | ATTR_CONFIGURABLE,
                )?;
            }
        }
        vm.trace_made(vm.native_roots[base])?;
        Ok(vm.native_roots[base])
    })();
    vm.native_roots.truncate(base);
    result
}

/// Whether a native has [[Construct]].
fn is_constructible(native: Native) -> bool {
    matches!(
        native,
        Native::ObjectCtor
            // Symbol and BigInt have [[Construct]], so a class may extend them, but `new`
            // throws (ECMA-262 20.4.1.1, 21.2.1.1).
            | Native::SymbolCtor
            | Native::BigIntCtor
            | Native::IteratorCtor
            | Native::AggregateErrorCtor
            | Native::SuppressedErrorCtor
            | Native::DisposableStackCtor
            | Native::AsyncDisposableStackCtor
            | Native::WeakRefCtor
            | Native::ShadowRealmCtor
            | Native::FinalizationRegistryCtor
            | Native::SharedArrayBufferCtor
            | Native::DataViewCtor
            | Native::StringCtor
            | Native::NumberCtor
            | Native::BooleanCtor
            | Native::ArrayCtor
            | Native::ErrorCtor
            | Native::TypeErrorCtor
            | Native::RangeErrorCtor
            | Native::ReferenceErrorCtor
            | Native::SyntaxErrorCtor
            | Native::EvalErrorCtor
            | Native::URIErrorCtor
            | Native::RegExpCtor
            | Native::DateCtor
            | Native::PromiseCtor
            | Native::FunctionCtor
            | Native::GeneratorFunctionCtor
            | Native::AsyncFunctionCtor
            | Native::AsyncGeneratorFunctionCtor
            | Native::MapCtor
            | Native::SetCtor
            | Native::WeakMapCtor
            | Native::WeakSetCtor
            | Native::ArrayBufferCtor
            // %TypedArray% has [[Construct]] although invoking it directly throws.
            | Native::TypedArrayAbstractCtor
            | Native::AbstractModuleSourceCtor
            | Native::Int8ArrayCtor
            | Native::Uint8ArrayCtor
            | Native::Uint8ClampedArrayCtor
            | Native::Int16ArrayCtor
            | Native::Uint16ArrayCtor
            | Native::Int32ArrayCtor
            | Native::Uint32ArrayCtor
            | Native::Float16ArrayCtor
            | Native::Float32ArrayCtor
            | Native::Float64ArrayCtor
            | Native::BigInt64ArrayCtor
            | Native::BigUint64ArrayCtor
            | Native::ProxyCtor
    )
}

/// Whether the native with table index `id` has [[Construct]].
/// Whether the built-in constructor `id` performs GetPrototypeFromConstructor itself, so the
/// generic native-construct path must not read `newTarget.prototype` a second time.
pub(crate) fn resolves_own_prototype_id(id: u16) -> bool {
    ALL.get(usize::from(id)).is_some_and(|&native| {
        matches!(
            native,
            Native::ObjectCtor
                | Native::ErrorCtor
                | Native::TypeErrorCtor
                | Native::RangeErrorCtor
                | Native::ReferenceErrorCtor
                | Native::SyntaxErrorCtor
                | Native::EvalErrorCtor
                | Native::URIErrorCtor
                | Native::AggregateErrorCtor
                | Native::SuppressedErrorCtor
                | Native::DataViewCtor
                | Native::ArrayBufferCtor
                | Native::SharedArrayBufferCtor
                | Native::PromiseCtor
                | Native::DisposableStackCtor
                | Native::AsyncDisposableStackCtor
                | Native::RegExpCtor
                | Native::MapCtor
                | Native::SetCtor
                | Native::WeakMapCtor
                | Native::WeakSetCtor
                | Native::Int8ArrayCtor
                | Native::Uint8ArrayCtor
                | Native::Uint8ClampedArrayCtor
                | Native::Int16ArrayCtor
                | Native::Uint16ArrayCtor
                | Native::Int32ArrayCtor
                | Native::Uint32ArrayCtor
                | Native::Float16ArrayCtor
                | Native::Float32ArrayCtor
                | Native::Float64ArrayCtor
                | Native::BigInt64ArrayCtor
                | Native::BigUint64ArrayCtor
        )
    })
}

pub(crate) fn is_constructible_id(id: u16) -> bool {
    match ALL.get(usize::from(id)) {
        Some(&native) => is_constructible(native),
        None => crate::temporal::is_constructible_id(id) || crate::intl::is_constructible_id(id),
    }
}

/// Whether `value` is %eval% of the current realm, which makes a call named `eval` a direct
/// eval; another realm's `eval` is called as an ordinary function.
pub(crate) fn is_realm_eval(vm: &Vm, value: Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    matches!(
        vm.heap.object(object).map(|record| record.kind),
        Ok(Kind::Native(id, realm))
            if realm == vm.realm_id && ALL.get(usize::from(id)) == Some(&Native::GlobalEval)
    )
}

/// Whether `id` is the number of the built-in `native`.
pub(crate) fn is_native(id: u16, native: Native) -> bool {
    ALL.get(usize::from(id)) == Some(&native)
}

/// Whether `value` is the built-in function `native`.
pub(crate) fn is_native_value(vm: &Vm, value: Value, native: Native) -> bool {
    if let Some((id, _)) = value.as_lazy_native() {
        return id == native as u16;
    }
    let Some(object) = value.as_object() else {
        return false;
    };
    matches!(
        vm.heap.object(object).map(|record| record.kind),
        Ok(Kind::Native(id, _)) if ALL.get(usize::from(id)) == Some(&native)
    )
}

/// Runs the built-in `id`. `new_target` is undefined for a call, and the constructor a `new`
/// names otherwise; a built-in constructor reads it through `Vm::native_new_target`.
/// `realm` is the realm the built-in belongs to, which it runs in.
/// Whether a call that ran out of memory can be made again after a collection. It must not have
/// changed anything that the same call would not change in the same way, and no script may have
/// run, which the caller checks.
#[cold]
pub(crate) fn is_repeatable(vm: &Vm, id: u16, this: Value, args: &[Value]) -> bool {
    let Some(&native) = ALL.get(usize::from(id)) else {
        return false;
    };
    match native {
        Native::ArrayCtor
        | Native::ArrayFill
        | Native::ArrayJoin
        | Native::ArrayToString
        | Native::ArrayConcat
        | Native::ArraySlice
        | Native::ArrayFlat
        | Native::ArrayWith
        | Native::ArrayToReversed
        | Native::ArrayToSorted
        | Native::ArrayToSpliced
        | Native::ArrayOf
        | Native::ArrayBufferCtor
        | Native::SharedArrayBufferCtor
        | Native::ArrayBufferSlice
        | Native::SharedArrayBufferSlice
        | Native::ArrayBufferResize
        | Native::SharedArrayBufferGrow
        | Native::TypedArraySlice
        | Native::TypedArrayToReversed
        | Native::TypedArrayToSorted
        | Native::TypedArrayWith
        | Native::TypedArrayJoin
        | Native::StringRepeat
        | Native::StringPadStart
        | Native::StringPadEnd
        | Native::StringConcat
        | Native::StringSlice
        | Native::StringSubstring
        | Native::StringToLowerCase
        | Native::StringToUpperCase
        | Native::StringNormalize
        | Native::StringFromCharCode
        | Native::JsonParse
        | Native::JsonStringify
        | Native::ObjectKeys
        | Native::ObjectValues
        | Native::ObjectEntries => true,
        // Only the growth of the array can fail, and it comes first.
        Native::ArrayPush => args.len() == 1,
        // A regular expression would start from where the first attempt left it.
        Native::StringReplace | Native::StringReplaceAll | Native::StringSplit => {
            this.as_string().is_some() && arg(args, 0).as_object().is_none()
        }
        // An iterator that was given would continue from where the first attempt left it.
        Native::Int8ArrayCtor
        | Native::Uint8ArrayCtor
        | Native::Uint8ClampedArrayCtor
        | Native::Int16ArrayCtor
        | Native::Uint16ArrayCtor
        | Native::Int32ArrayCtor
        | Native::Uint32ArrayCtor
        | Native::Float16ArrayCtor
        | Native::Float32ArrayCtor
        | Native::Float64ArrayCtor
        | Native::BigInt64ArrayCtor
        | Native::BigUint64ArrayCtor => arg(args, 0).as_object().is_none_or(|source| {
            vm.heap.object(source).is_ok_and(|source| {
                matches!(
                    source.kind,
                    Kind::Array | Kind::TypedArray { .. } | Kind::ArrayBuffer { .. }
                )
            })
        }),
        _ => false,
    }
}

pub fn call_native(
    vm: &mut Vm,
    id: u16,
    realm: u16,
    this: Value,
    args: &[Value],
    new_target: Value,
) -> VmResult<Value> {
    if realm != vm.realm_id {
        return call_native_in_realm(vm, id, realm, this, args, new_target);
    }
    let saved = core::mem::replace(&mut vm.native_new_target, new_target);
    let result = dispatch_native(vm, id, this, args, !new_target.is_undefined());
    vm.native_new_target = saved;
    result
}

/// Runs a built-in of another realm in that realm, then returns to the caller's.
#[cold]
#[inline(never)]
fn call_native_in_realm(
    vm: &mut Vm,
    id: u16,
    realm: u16,
    this: Value,
    args: &[Value],
    new_target: Value,
) -> VmResult<Value> {
    // `new` of a function that is not a constructor throws in the caller's realm.
    if !new_target.is_undefined() && !is_constructible_id(id) {
        return Err(vm.throw_error(ErrorKind::Type, "value is not a constructor"));
    }
    vm.in_realm(realm, |vm| {
        call_native(vm, id, realm, this, args, new_target)
    })
}

fn dispatch_native(
    vm: &mut Vm,
    id: u16,
    this: Value,
    args: &[Value],
    construct: bool,
) -> VmResult<Value> {
    let Some(&native) = ALL.get(usize::from(id)) else {
        if id >= crate::intl::BASE {
            return crate::intl::dispatch(vm, id, this, args, construct);
        }
        return crate::temporal::dispatch(vm, id, this, args, construct);
    };
    if construct && !is_constructible(native) {
        return Err(vm.throw_error(ErrorKind::Type, "value is not a constructor"));
    }
    match native {
        Native::Noop => Ok(Value::UNDEFINED),
        Native::ObjectCtor => {
            // A subclass of Object gets its own object, and the value it passed is ignored.
            let new_target = vm.native_new_target;
            if !new_target.is_undefined() && !is_native_value(vm, new_target, Native::ObjectCtor) {
                return vm.construct_receiver(new_target);
            }
            let value = arg(args, 0);
            if value.as_object().is_some() {
                return Ok(value);
            }
            if value.is_nullish() {
                let proto = Value::object(vm.realm.object_proto);
                return Ok(Value::object(vm.heap.alloc_object(proto, Kind::Ordinary)?));
            }
            let proto = vm.primitive_proto(value, None)?;
            Ok(Value::object(vm.wrap_primitive(proto, value)?))
        }
        Native::ObjectToString => object_to_string(vm, this),
        Native::ObjectValueOf => array_receiver(vm, this),
        Native::ObjectHasOwnProperty => {
            // ECMA-262 converts the key before converting the receiver.
            let name = vm.coerce_property_key(arg(args, 0))?;
            if this.is_nullish() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Object.prototype.hasOwnProperty called on null or undefined",
                ));
            }
            let key = match this.as_object() {
                Some(object) => vm.lookup_key(name, object)?,
                None => vm.property_key(name, false)?,
            };
            match this.as_object() {
                Some(object) => Ok(Value::bool(vm.has_own(object, key)?)),
                // A string's wrapper owns its index properties and `length`.
                None => Ok(Value::bool(match (this.as_string(), key) {
                    (Some(string), Key::Index(index)) => {
                        (index as usize) < vm.heap.string_len(string)?
                    }
                    (Some(_), Key::Atom(names::LENGTH)) => true,
                    _ => false,
                })),
            }
        }
        Native::ObjectHasOwn => {
            let receiver = arg(args, 0);
            if receiver.is_nullish() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Cannot convert null or undefined to object",
                ));
            }
            let name = vm.coerce_property_key(arg(args, 1))?;
            let key = match receiver.as_object() {
                Some(object) => vm.lookup_key(name, object)?,
                None => vm.property_key(name, false)?,
            };
            match receiver.as_object() {
                Some(object) => Ok(Value::bool(vm.has_own(object, key)?)),
                None => Ok(Value::bool(match (receiver.as_string(), key) {
                    (Some(string), Key::Index(index)) => {
                        (index as usize) < vm.heap.string_len(string)?
                    }
                    (Some(_), Key::Atom(names::LENGTH)) => true,
                    _ => false,
                })),
            }
        }
        Native::ObjectIs => {
            let left = arg(args, 0);
            let right = arg(args, 1);
            let equal = match (left.as_number(), right.as_number()) {
                (Some(left), Some(right)) => {
                    left.to_bits() == right.to_bits() || (left.is_nan() && right.is_nan())
                }
                _ => vm.strict_equals(left, right)?,
            };
            Ok(Value::bool(equal))
        }
        Native::ArrayCtor => {
            let proto = Value::object(vm.realm.array_proto);
            let array = vm.heap.alloc_object(proto, Kind::Array)?;
            if let [length] = args {
                if let Some(number) = length.as_number() {
                    let valid = number >= 0.0 && number.fract() == 0.0 && number < 4_294_967_296.0;
                    if !valid {
                        return Err(vm.throw_error(ErrorKind::Range, "Invalid array length"));
                    }
                    vm.store_array_length(array, number as u32)?;
                    return Ok(Value::object(array));
                }
            }
            let count = u32::try_from(args.len()).map_err(|_| Fault::OUT_OF_MEMORY)?;
            vm.heap.reserve_element_capacity(array, count)?;
            for (index, &value) in args.iter().enumerate() {
                vm.heap.set_element(array, index as u32, value)?;
            }
            Ok(Value::object(array))
        }
        Native::ArrayIsArray => Ok(Value::bool(is_array_value(vm, arg(args, 0))?)),
        Native::ArrayPush => {
            if let Some(length) = vm.try_append_packed_array(this, args)? {
                return Ok(length);
            }
            let object = array_receiver(vm, this)?;
            let length = length_before_append(vm, object, args.len())?;
            let end = length + args.len() as u64;
            for (offset, &value) in args.iter().enumerate() {
                set_index(vm, object, length + offset as u64, value)?;
            }
            set_length(vm, object, end)?;
            Ok(Value::number(end as f64))
        }
        Native::ArrayPop => {
            if let Some(value) = vm.try_pop_packed_array(this)? {
                return Ok(value);
            }
            let object = array_receiver(vm, this)?;
            let length = array_index_length(vm, object)?;
            if length == 0 {
                set_length(vm, object, 0)?;
                return Ok(Value::UNDEFINED);
            }
            let index = length - 1;
            let value = get_index(vm, object, index)?;
            delete_index(vm, object, index)?;
            set_length(vm, object, index)?;
            Ok(value)
        }
        Native::ArrayJoin => {
            let receiver = array_receiver(vm, this)?;
            let array = receiver
                .as_object()
                .ok_or(Exn(&Failure::Internal("array receiver")))?;
            // Length is captured before separator coercion, which can run script.
            let length = array_index_length(vm, receiver)?;
            // An Array may contain itself directly or through other arrays. A join that
            // re-enters on an already-active receiver contributes an empty string.
            if vm.joining.contains(&array) {
                return vm.intern_value("");
            }
            let separator = match arg(args, 0) {
                value if value.is_undefined() => JsStr::from_str_lossless(","),
                value => vm.coerce_js_string(value)?,
            };
            vm.joining.try_reserve(1).map_err(|_| Exn::OUT_OF_MEMORY)?;
            vm.joining.push(array);
            let result = vm.with_roots(&[receiver], |vm, at| {
                let heap_limit = vm.heap.stats().limit_bytes;
                let mut units = TextBuilder::new();
                let mut work = Work::new();
                for index in 0..length {
                    work.add(vm, 1)?;
                    if index > 0 {
                        work.add(vm, separator.len())?;
                        append_join_units(&mut units, &separator, heap_limit)?;
                    }
                    let receiver = vm.native_roots[at];
                    let own = vm.element_run(receiver, index, index + 1)?.first().copied();
                    let element = match own {
                        Some(element) => element,
                        None => get_index(vm, receiver, index)?,
                    };
                    if let Some(number) = element.as_number() {
                        let count = append_number(&mut units, number, heap_limit)?;
                        work.add(vm, count)?;
                    } else if !element.is_nullish() {
                        let text = flat_text(vm, element)?;
                        let text = vm.heap.string(text)?;
                        let count = text.len();
                        append_join_units(&mut units, text, heap_limit)?;
                        work.add(vm, count)?;
                        vm.collect_between();
                    }
                }
                work.finish(vm)?;
                vm.built_value(units)
            });
            vm.joining.pop();
            if vm.joining.is_empty() {
                // Do not retain an uncharged scratch capacity between evaluations.
                vm.joining = Vec::new();
            }
            result
        }
        Native::ArrayToString => {
            // The realm builder has interned `join` on Array.prototype.
            let join = vm
                .heap
                .atoms
                .lookup(&JsStr::from_str_lossless("join"))
                .ok_or(Exn(&Failure::Internal("missing Array.prototype.join atom")))?;
            let function = vm.get_named_uncached(this, join)?;
            if vm.is_callable(function) {
                vm.call_value(function, this, &[])
            } else {
                object_to_string(vm, this)
            }
        }
        Native::ArrayIndexOf => {
            let object = array_receiver(vm, this)?;
            let needle = arg(args, 0);
            // ECMA-262 reads the length before coercing fromIndex, and an empty array
            // returns -1 without coercing it at all.
            let length = array_index_length(vm, object)?;
            if length == 0 {
                return Ok(Value::number(-1.0));
            }
            let start = relative_index(number_arg(vm, args, 1)?, length as usize) as u64;
            let mut work = Work::new();
            let mut index = start;
            while index < length {
                let (next, found) = vm.search_run(object, needle, index, length, false)?;
                if found {
                    return Ok(Value::number(next as f64));
                }
                index = next;
                if index == length {
                    break;
                }
                work.add(vm, 1)?;
                if let Some(element) = present_element(vm, object, index)? {
                    if vm.strict_equals(element, needle)? {
                        work.finish(vm)?;
                        return Ok(Value::number(index as f64));
                    }
                }
                index += 1;
            }
            work.finish(vm)?;
            Ok(Value::number(-1.0))
        }
        Native::ArrayIncludes => {
            let needle = arg(args, 0);
            let length = array_like_length(vm, this)?;
            if length == 0 {
                return Ok(Value::FALSE);
            }
            let start = relative_index(number_arg(vm, args, 1)?, length);
            let mut work = Work::new();
            let (mut index, length) = (start as u64, length as u64);
            while index < length {
                let (next, found) = vm.search_run(this, needle, index, length, true)?;
                if found {
                    return Ok(Value::TRUE);
                }
                index = next;
                if index == length {
                    break;
                }
                work.add(vm, 1)?;
                let element = vm.get_keyed(this, Value::number(index as f64))?;
                index += 1;
                let equal = vm.strict_equals(element, needle)?
                    || (element.as_number().is_some_and(f64::is_nan)
                        && needle.as_number().is_some_and(f64::is_nan));
                if equal {
                    work.finish(vm)?;
                    return Ok(Value::TRUE);
                }
            }
            work.finish(vm)?;
            Ok(Value::FALSE)
        }
        Native::ArrayAt => {
            let length = array_like_length(vm, this)?;
            let relative = number_arg(vm, args, 0)?;
            if relative.is_infinite() {
                return Ok(Value::UNDEFINED);
            }
            let relative = crate::string::to_integer(relative);
            let index = if relative < 0.0 {
                length as f64 + relative
            } else {
                relative
            };
            if index < 0.0 || index >= length as f64 {
                return Ok(Value::UNDEFINED);
            }
            vm.get_keyed(this, Value::number(index))
        }
        Native::FunctionCall => {
            if !vm.is_callable(this) {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Function.prototype.call called on non-function",
                ));
            }
            let rest = args.get(1..).unwrap_or_default();
            vm.tail_call(this, arg(args, 0), rest)
        }
        Native::FunctionApply => {
            if !vm.is_callable(this) {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Function.prototype.apply called on non-function",
                ));
            }
            let argument_array = arg(args, 1);
            if argument_array.is_nullish() {
                return vm.tail_call(this, arg(args, 0), &[]);
            }
            if argument_array.as_object().is_none() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "CreateListFromArrayLike requires an object",
                ));
            }
            let values = argument_list(vm, argument_array)?;
            vm.tail_call(this, arg(args, 0), &values)
        }
        Native::ErrorCtor
        | Native::TypeErrorCtor
        | Native::RangeErrorCtor
        | Native::ReferenceErrorCtor
        | Native::SyntaxErrorCtor
        | Native::EvalErrorCtor
        | Native::URIErrorCtor => {
            let proto = match native {
                Native::TypeErrorCtor => vm.realm.type_error_proto,
                Native::RangeErrorCtor => vm.realm.range_error_proto,
                Native::ReferenceErrorCtor => vm.realm.reference_error_proto,
                Native::SyntaxErrorCtor => vm.realm.syntax_error_proto,
                Native::EvalErrorCtor => vm.realm.eval_error_proto,
                Native::URIErrorCtor => vm.realm.uri_error_proto,
                _ => vm.realm.error_proto,
            };
            create_error(vm, proto, arg(args, 0), arg(args, 1))
        }
        Native::ErrorToString => {
            if this.as_object().is_none() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Error.prototype.toString called on non-object",
                ));
            }
            let name = vm.get_named_uncached(this, names::NAME)?;
            let name = if name.is_undefined() {
                JsStr::from_str_lossless("Error")
            } else {
                vm.coerce_js_string(name)?
            };
            let message = vm.get_named_uncached(this, names::MESSAGE)?;
            let message = if message.is_undefined() {
                JsStr::from_str_lossless("")
            } else {
                vm.coerce_js_string(message)?
            };
            let joined = match (name.is_empty(), message.is_empty()) {
                (_, true) => name,
                (true, false) => message,
                (false, false) => name
                    .concat(&JsStr::known(": "))
                    .and_then(|text| text.concat(&message))
                    .ok_or(Exn::OUT_OF_MEMORY)?,
            };
            vm.alloc_string_value(joined)
        }
        Native::ErrorStackGet => error_stack_get(vm, this),
        Native::ErrorStackSet => error_stack_set(vm, this, arg(args, 0)),
        Native::StringCtor => {
            let string = if args.is_empty() {
                vm.intern_value("")?
            } else if let (false, Some(symbol)) = (construct, arg(args, 0).as_symbol()) {
                // String(symbol) describes the symbol instead of converting it.
                symbol_descriptive_string(vm, symbol)?
            } else {
                vm.coerce_string_value(arg(args, 0))?
            };
            if !construct {
                return Ok(string);
            }
            let proto = vm.realm.string_proto;
            Ok(Value::object(vm.wrap_primitive(proto, string)?))
        }
        Native::StringFromCharCode if args.len() == 1 => {
            let number = number_arg(vm, args, 0)?;
            vm.charge_native_work(1)?;
            vm.unit_string(crate::string::to_uint32(number) as u16)
        }
        Native::StringFromCharCode | Native::StringFromCodePoint => {
            let capacity = args.len().checked_mul(2).ok_or(Exn::OUT_OF_MEMORY)?;
            if args.len() > vm.heap.stats().limit_bytes {
                return Err(Exn::OUT_OF_MEMORY);
            }
            let mut units: Vec<u16> = Vec::new();
            units
                .try_reserve_exact(capacity)
                .map_err(|_| Exn::OUT_OF_MEMORY)?;
            let mut work = Work::new();
            for index in 0..args.len() {
                work.add(vm, 1)?;
                let number = number_arg(vm, args, index)?;
                if native == Native::StringFromCharCode {
                    units.push(crate::string::to_uint32(number) as u16);
                } else {
                    if !number.is_finite()
                        || number < 0.0
                        || number > 0x10FFFF as f64
                        || number.fract() != 0.0
                    {
                        return Err(vm.throw_error(ErrorKind::Range, "Invalid code point"));
                    }
                    let point = number as u32;
                    if point <= 0xFFFF {
                        units.push(point as u16);
                    } else {
                        let point = point - 0x10000;
                        units.push(0xD800 | ((point >> 10) as u16));
                        units.push(0xDC00 | ((point & 0x3FF) as u16));
                    }
                }
            }
            work.finish(vm)?;
            vm.units_value(&units)
        }
        Native::StringCharCodeAt => {
            let text = unread_text(vm, this)?;
            let position = number_arg(vm, args, 0)?;
            let position = crate::string::to_integer(position);
            if position < 0.0 {
                return Ok(Value::number(f64::NAN));
            }
            let unit = vm.heap.unit_at(text, position as usize)?;
            Ok(Value::number(unit.map_or(f64::NAN, f64::from)))
        }
        Native::StringCodePointAt => {
            let text = unread_text(vm, this)?;
            let position = number_arg(vm, args, 0)?;
            let position = crate::string::to_integer(position);
            if position < 0.0 || position >= vm.heap.string_len(text)? as f64 {
                return Ok(Value::UNDEFINED);
            }
            let index = position as usize;
            let first = vm.heap.unit_at(text, index)?;
            let first = first.ok_or(Exn(&Failure::Internal("string index")))?;
            let code_point = if (0xD800..=0xDBFF).contains(&first) {
                match vm.heap.unit_at(text, index + 1)? {
                    Some(second) if (0xDC00..=0xDFFF).contains(&second) => {
                        0x10000 + (u32::from(first - 0xD800) << 10) + u32::from(second - 0xDC00)
                    }
                    _ => u32::from(first),
                }
            } else {
                u32::from(first)
            };
            Ok(Value::number(f64::from(code_point)))
        }
        Native::StringAt => {
            let text = unread_text(vm, this)?;
            let relative = number_arg(vm, args, 0)?;
            if relative.is_infinite() {
                return Ok(Value::UNDEFINED);
            }
            let relative = crate::string::to_integer(relative);
            let length = vm.heap.string_len(text)? as f64;
            let index = if relative < 0.0 {
                length + relative
            } else {
                relative
            };
            if index < 0.0 || index >= length {
                return Ok(Value::UNDEFINED);
            }
            let unit = vm.heap.unit_at(text, index as usize)?;
            let unit = unit.ok_or(Exn(&Failure::Internal("string index")))?;
            vm.unit_string(unit)
        }
        Native::StringIndexOf => {
            let text = this_text(vm, this)?;
            let search = flat_text(vm, arg(args, 0))?;
            let start = number_arg(vm, args, 1)?;
            let start = crate::string::to_integer(start);
            let start = start.clamp(0.0, vm.heap.string(text)?.len() as f64) as usize;
            let found = find_text(vm, text, search, start)?;
            Ok(Value::number(found.map_or(-1.0, |index| index as f64)))
        }
        Native::StringCharAt => {
            let text = unread_text(vm, this)?;
            let position = integer_arg(vm, args, 0)?;
            if position < 0.0 || position >= vm.heap.string_len(text)? as f64 {
                return vm.intern_value("");
            }
            let unit = vm.heap.unit_at(text, position as usize)?;
            let unit = unit.ok_or(Exn(&Failure::Internal("string index")))?;
            vm.unit_string(unit)
        }
        Native::StringConcat => {
            let mut out = TextBuilder::new();
            let receiver = this_text(vm, this)?;
            out.push(vm.heap.string(receiver)?)
                .ok_or(Exn::OUT_OF_MEMORY)?;
            for &value in args {
                let text = flat_text(vm, value)?;
                out.push(vm.heap.string(text)?).ok_or(Exn::OUT_OF_MEMORY)?;
            }
            vm.built_value(out)
        }
        Native::StringLastIndexOf => {
            let text = this_text(vm, this)?;
            let wanted = flat_text(vm, arg(args, 0))?;
            // The position is coerced even when it is not used, and NaN means +Infinity.
            let position = number_arg(vm, args, 1)?;
            let (string, search) = (vm.heap.string(text)?, vm.heap.string(wanted)?);
            let position = if position.is_nan() {
                f64::INFINITY
            } else {
                position.trunc()
            };
            let length = string.len();
            if search.len() > length {
                return Ok(Value::number(-1.0));
            }
            let mut index = position.clamp(0.0, (length - search.len()) as f64) as usize;
            loop {
                let mut steps = 0;
                while steps < Work::BATCH as usize {
                    let (string, search) = (vm.heap.string(text)?, vm.heap.string(wanted)?);
                    let same = (0..search.len())
                        .take_while(|&offset| string.unit(index + offset) == search.unit(offset))
                        .count();
                    if same == search.len() {
                        return Ok(Value::number(index as f64));
                    }
                    if index == 0 {
                        return Ok(Value::number(-1.0));
                    }
                    index -= 1;
                    steps += same + 1;
                }
                vm.charge_native_work(steps as u64)?;
            }
        }
        Native::StringSubstring => {
            let text = unread_text(vm, this)?;
            let length = vm.heap.string_len(text)?;
            let start = clamp_integer(number_arg(vm, args, 0)?, length);
            let end = if arg(args, 1).is_undefined() {
                length
            } else {
                clamp_integer(number_arg(vm, args, 1)?, length)
            };
            substring_value(vm, text, start.min(end), start.max(end))
        }
        Native::StringSubstr => {
            let text = unread_text(vm, this)?;
            let length = vm.heap.string_len(text)?;
            let start = integer_arg(vm, args, 0)?;
            let start = if start < 0.0 {
                (length as f64 + start).max(0.0)
            } else {
                start.min(length as f64)
            } as usize;
            let remaining = (length - start) as f64;
            let count = if arg(args, 1).is_undefined() {
                remaining
            } else {
                integer_arg(vm, args, 1)?.clamp(0.0, remaining)
            } as usize;
            substring_value(vm, text, start, start + count)
        }
        Native::StringToString => {
            let data = primitive_data(vm, this)?;
            match data.as_string() {
                Some(_) => Ok(data),
                None => Err(vm.throw_error(
                    ErrorKind::Type,
                    "String.prototype.toString requires that 'this' be a String",
                )),
            }
        }
        Native::StringTrim | Native::StringTrimStart | Native::StringTrimEnd => {
            let text = this_text(vm, this)?;
            let string = vm.heap.string(text)?;
            let blank = |index| string.unit(index).is_some_and(is_js_whitespace);
            let mut start = 0;
            let mut end = string.len();
            if native != Native::StringTrimEnd {
                while start < end && blank(start) {
                    start += 1;
                }
            }
            if native != Native::StringTrimStart {
                while end > start && blank(end - 1) {
                    end -= 1;
                }
            }
            substring_value(vm, text, start, end)
        }
        Native::StringAnchor
        | Native::StringBig
        | Native::StringBlink
        | Native::StringBold
        | Native::StringFixed
        | Native::StringFontcolor
        | Native::StringFontsize
        | Native::StringItalics
        | Native::StringLink
        | Native::StringSmall
        | Native::StringStrike
        | Native::StringSub
        | Native::StringSup => create_html(vm, native, this, arg(args, 0)),
        Native::StringPadStart | Native::StringPadEnd => {
            let text = this_text(vm, this)?;
            let length = vm.heap.string(text)?.len();
            let max = to_length(number_arg(vm, args, 0)?);
            let filler = if arg(args, 1).is_undefined() {
                JsStr::from_str_lossless(" ")
            } else {
                vm.coerce_js_string(arg(args, 1))?
            };
            if max <= length || filler.is_empty() {
                return Ok(Value::string(text));
            }
            let fill_length = max - length;
            if fill_length > MAX_STRING_UNITS {
                return Err(vm.throw_error(ErrorKind::Range, "Invalid string length"));
            }
            let string = vm.heap.string(text)?;
            let mut out = TextBuilder::new();
            let pad = |out: &mut TextBuilder| {
                for _ in 0..fill_length / filler.len() {
                    out.push(&filler)?;
                }
                out.push_range(&filler, 0, fill_length % filler.len())
            };
            out.reserve_like(string, max)
                .and_then(|()| {
                    if native == Native::StringPadStart {
                        pad(&mut out)?;
                        out.push(string)
                    } else {
                        out.push(string)?;
                        pad(&mut out)
                    }
                })
                .ok_or(Exn::OUT_OF_MEMORY)?;
            vm.built_value(out)
        }
        Native::StringToLowerCase | Native::StringToUpperCase => {
            let text = this_text(vm, this)?;
            // ASCII letters change into each other, one for one.
            if let JsStr::Latin1(bytes) = vm.heap.string(text)? {
                if bytes.is_ascii() {
                    let mut copy = Vec::new();
                    copy.try_reserve_exact(bytes.len())
                        .map_err(|_| Exn::OUT_OF_MEMORY)?;
                    copy.extend_from_slice(bytes);
                    if native == Native::StringToLowerCase {
                        copy.make_ascii_lowercase();
                    } else {
                        copy.make_ascii_uppercase();
                    }
                    return vm.alloc_string_value(JsStr::Latin1(copy.into()));
                }
            }
            let units = units_of(vm.heap.string(text)?)?;
            let converted =
                crate::unicode_case::change_case(&units, native == Native::StringToLowerCase);
            vm.units_value(&converted)
        }
        Native::StringToLocaleLowerCase | Native::StringToLocaleUpperCase => {
            let string = this_string(vm, this)?;
            let units = units_of(&string)?;
            let special = if vm.realm.has_intl() {
                crate::intl::special_casing(vm, arg(args, 0))?
            } else {
                None
            };
            let lower_case = native == Native::StringToLocaleLowerCase;
            let converted = match special {
                Some(language) => crate::unicode_case::change_case_in(language, &units, lower_case),
                None => crate::unicode_case::change_case(&units, lower_case),
            };
            vm.units_value(&converted)
        }
        Native::StringLocaleCompare => {
            // Canonically equivalent strings compare equal, so both are compared in NFC.
            let string = this_string(vm, this)?;
            let other = vm.coerce_js_string(arg(args, 0))?;
            if vm.realm.has_intl() {
                let (locales, options) = (arg(args, 1), arg(args, 2));
                return crate::intl::locale_compare(vm, &string, &other, locales, options);
            }
            // Latin-1 text is in NFC as it is.
            let order = if let (JsStr::Latin1(left), JsStr::Latin1(right)) = (&string, &other) {
                left.cmp(right)
            } else {
                let normalized = |string: &JsStr| {
                    let mut units = Vec::new();
                    string.push_units_to(&mut units);
                    crate::normalization::normalize(&units, crate::normalization::Form::Nfc)
                };
                normalized(&string).cmp(&normalized(&other))
            };
            Ok(Value::number(f64::from(order as i8)))
        }
        Native::StringIsWellFormed | Native::StringToWellFormed => {
            let text = this_text(vm, this)?;
            let string = vm.heap.string(text)?;
            if matches!(string, JsStr::Latin1(_)) {
                // It has no surrogates.
                return Ok(if native == Native::StringIsWellFormed {
                    Value::TRUE
                } else {
                    Value::string(text)
                });
            }
            let mut units = units_of(string)?;
            let mut changed = false;
            let mut index = 0;
            while index < units.len() {
                let unit = units[index];
                let paired = (0xD800..=0xDBFF).contains(&unit)
                    && units
                        .get(index + 1)
                        .is_some_and(|next| (0xDC00..=0xDFFF).contains(next));
                if paired {
                    index += 2;
                    continue;
                }
                if (0xD800..=0xDFFF).contains(&unit) {
                    changed = true;
                    units[index] = 0xFFFD;
                }
                index += 1;
            }
            if native == Native::StringIsWellFormed {
                return Ok(Value::bool(!changed));
            }
            vm.units_value(&units)
        }
        Native::StringSlice => {
            let text = unread_text(vm, this)?;
            let length = vm.heap.string_len(text)?;
            let start = relative_index(number_arg(vm, args, 0)?, length);
            let end = if arg(args, 1).is_undefined() {
                length
            } else {
                relative_index(number_arg(vm, args, 1)?, length)
            };
            substring_value(vm, text, start, end)
        }
        Native::StringIncludes | Native::StringStartsWith | Native::StringEndsWith => {
            let text = this_text(vm, this)?;
            if crate::regexp_builtins::is_regexp(vm, arg(args, 0))? {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "First argument must not be a regular expression",
                ));
            }
            let search = flat_text(vm, arg(args, 0))?;
            let length = vm.heap.string(text)?.len();
            let position = if native == Native::StringEndsWith && arg(args, 1).is_undefined() {
                length
            } else {
                string_position(number_arg(vm, args, 1)?, length)
            };
            let count = vm.heap.string(search)?.len();
            let start = match native {
                Native::StringIncludes => {
                    return Ok(Value::bool(
                        find_text(vm, text, search, position)?.is_some(),
                    ));
                }
                Native::StringStartsWith => (count <= length - position).then_some(position),
                _ => position.checked_sub(count),
            };
            let Some(start) = start else {
                return Ok(Value::bool(false));
            };
            vm.charge_native_work(count as u64)?;
            let found = code_units_match(vm.heap.string(text)?, vm.heap.string(search)?, start);
            Ok(Value::bool(found))
        }
        Native::StringRepeat => {
            let string = this_string(vm, this)?;
            let count = number_arg(vm, args, 0)?;
            let count = crate::string::to_integer(count);
            if count < 0.0 || count.is_infinite() {
                return Err(vm.throw_error(ErrorKind::Range, "Invalid count value"));
            }
            if string.is_empty() || count == 0.0 {
                return vm.intern_value("");
            }
            let count = count as usize;
            let total = string.len().checked_mul(count).ok_or(Exn::OUT_OF_MEMORY)?;
            if total > MAX_STRING_UNITS || total > vm.heap.stats().limit_bytes {
                return Err(Exn::OUT_OF_MEMORY);
            }
            let mut out = TextBuilder::new();
            out.reserve_like(&string, total).ok_or(Exn::OUT_OF_MEMORY)?;
            let mut work = Work::new();
            for _ in 0..count {
                work.add(vm, string.len())?;
                out.push(&string).ok_or(Exn::OUT_OF_MEMORY)?;
            }
            work.finish(vm)?;
            vm.built_value(out)
        }
        Native::NumberCtor => {
            let number = if args.is_empty() {
                0.0
            } else {
                // A BigInt argument converts to the nearest number, as ToNumeric's result does.
                let numeric = vm.coerce_numeric(arg(args, 0))?;
                if let Some(small) = numeric.as_small_bigint() {
                    small as f64
                } else if numeric.is_bigint() {
                    vm.read_bigint(numeric)?.to_f64()
                } else {
                    numeric.as_number().unwrap_or(f64::NAN)
                }
            };
            if !construct {
                return Ok(Value::number(number));
            }
            let proto = vm.realm.number_proto;
            Ok(Value::object(
                vm.wrap_primitive(proto, Value::number(number))?,
            ))
        }
        Native::NumberValueOf => Ok(Value::number(this_number(vm, this)?)),
        Native::NumberToString => {
            let number = this_number(vm, this)?;
            let radix = if arg(args, 0).is_undefined() {
                10.0
            } else {
                integer_arg(vm, args, 0)?
            };
            if !(2.0..=36.0).contains(&radix) {
                return Err(vm.throw_error(
                    ErrorKind::Range,
                    "toString() radix must be between 2 and 36",
                ));
            }
            let text = if radix == 10.0 {
                number_to_string(number)
            } else {
                crate::radix_text::number_text(number, radix as u32)
            };
            vm.text_value(&text)
        }
        Native::NumberToLocaleString => {
            // Without locale data, the result is the same as `toString()` in radix 10.
            let number = this_number(vm, this)?;
            if vm.realm.has_intl() {
                return crate::intl::format_number(vm, Value::number(number), args);
            }
            vm.alloc_string_value(JsStr::from_number(number))
        }
        Native::NumberToExponential => {
            let number = this_number(vm, this)?;
            let requested = if arg(args, 0).is_undefined() {
                None
            } else {
                Some(integer_arg(vm, args, 0)?)
            };
            let text = if !number.is_finite() {
                number_to_string(number)
            } else {
                if requested.is_some_and(|digits| !(0.0..=100.0).contains(&digits)) {
                    return Err(vm.throw_error(
                        ErrorKind::Range,
                        "toExponential() argument must be between 0 and 100",
                    ));
                }
                let (digits, exponent) = match requested {
                    Some(fraction) => significant_digits(number.abs(), fraction as usize + 1),
                    None => shortest_digits(number.abs()),
                };
                let body = exponential_string(&digits, exponent);
                if number < 0.0 {
                    format!("-{body}")
                } else {
                    body
                }
            };
            vm.text_value(&text)
        }
        Native::NumberToPrecision => {
            let number = this_number(vm, this)?;
            if arg(args, 0).is_undefined() {
                return vm.alloc_string_value(JsStr::from_number(number));
            }
            let precision = integer_arg(vm, args, 0)?;
            if !number.is_finite() {
                return vm.alloc_string_value(JsStr::from_number(number));
            }
            if !(1.0..=100.0).contains(&precision) {
                return Err(vm.throw_error(
                    ErrorKind::Range,
                    "toPrecision() argument must be between 1 and 100",
                ));
            }
            let (digits, exponent) = significant_digits(number.abs(), precision as usize);
            let body = precision_string(&digits, exponent);
            let text = if number < 0.0 {
                format!("-{body}")
            } else {
                body
            };
            vm.text_value(&text)
        }
        Native::NumberToFixed => {
            let number = this_number(vm, this)?;
            let digits = integer_arg(vm, args, 0)?;
            if !(0.0..=100.0).contains(&digits) {
                return Err(vm.throw_error(
                    ErrorKind::Range,
                    "toFixed() digits argument must be between 0 and 100",
                ));
            }
            let text = if number.is_finite() && number.abs() < 1e21 {
                fixed_text(number, digits as usize)
            } else {
                NumberText::of(number)
            };
            vm.alloc_string_value(JsStr::Latin1(text.as_bytes().into()))
        }
        Native::NumberIsFinite => Ok(Value::bool(
            arg(args, 0).as_number().is_some_and(f64::is_finite),
        )),
        Native::NumberIsNaN => Ok(Value::bool(
            arg(args, 0).as_number().is_some_and(f64::is_nan),
        )),
        Native::NumberIsInteger => {
            Ok(Value::bool(arg(args, 0).as_number().is_some_and(
                |number| number.is_finite() && number.fract() == 0.0,
            )))
        }
        Native::NumberIsSafeInteger => Ok(Value::bool(arg(args, 0).as_number().is_some_and(
            |number| {
                number.is_finite()
                    && number.fract() == 0.0
                    && number.abs() <= 9_007_199_254_740_991.0
            },
        ))),
        Native::IsNaN => Ok(Value::bool(number_arg(vm, args, 0)?.is_nan())),
        Native::GlobalIsFinite => Ok(Value::bool(number_arg(vm, args, 0)?.is_finite())),
        Native::GlobalIsNaN => Ok(Value::bool(number_arg(vm, args, 0)?.is_nan())),
        Native::GlobalEval => {
            let source = arg(args, 0);
            if source.as_string().is_none() {
                return Ok(source);
            }
            let text = vm.coerce_js_string(source)?;
            crate::global_eval(vm, &text)
        }
        Native::HostEvalScript => {
            let text = vm.coerce_js_string(arg(args, 0))?;
            crate::eval_script(vm, &text)
        }
        Native::HostCreateRealm => vm.host_create_realm(),
        // Test262's IsHTMLDDA returns null when called with no argument or "".
        Native::HostHtmlDda => Ok(Value::NULL),
        Native::HostFunction => crate::host::call(vm, args),
        Native::GlobalParseInt => parse_int(vm, args),
        Native::GlobalParseFloat => parse_float(vm, args),
        Native::BooleanCtor => {
            let boolean = Value::bool(vm.to_boolean(arg(args, 0))?);
            if !construct {
                return Ok(boolean);
            }
            let proto = vm.realm.boolean_proto;
            Ok(Value::object(vm.wrap_primitive(proto, boolean)?))
        }
        Native::BooleanToString => match primitive_data(vm, this)?.as_bool() {
            Some(value) => {
                let text = if value { "true" } else { "false" };
                vm.text_value(text)
            }
            None => Err(vm.throw_error(
                ErrorKind::Type,
                "Boolean.prototype.toString requires that 'this' be a Boolean",
            )),
        },
        Native::BooleanValueOf => match primitive_data(vm, this)?.as_bool() {
            Some(value) => Ok(Value::bool(value)),
            None => Err(vm.throw_error(
                ErrorKind::Type,
                "Boolean.prototype.valueOf requires that 'this' be a Boolean",
            )),
        },
        Native::MathFloor => Ok(Value::number(number_arg(vm, args, 0)?.floor())),
        Native::MathCeil => Ok(Value::number(number_arg(vm, args, 0)?.ceil())),
        Native::MathAbs => Ok(Value::number(number_arg(vm, args, 0)?.abs())),
        Native::MathSqrt => Ok(Value::number(number_arg(vm, args, 0)?.sqrt())),
        Native::MathMax | Native::MathMin => {
            let is_max = native == Native::MathMax;
            let mut result = if is_max {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            };
            let mut saw_nan = false;
            for index in 0..args.len() {
                let value = number_arg(vm, args, index)?;
                if value.is_nan() {
                    saw_nan = true;
                } else if is_max {
                    // +0 is larger than -0.
                    if value > result || (value == 0.0 && result == 0.0 && value.is_sign_positive())
                    {
                        result = value;
                    }
                } else if value < result
                    || (value == 0.0 && result == 0.0 && value.is_sign_negative())
                {
                    result = value;
                }
            }
            Ok(Value::number(if saw_nan { f64::NAN } else { result }))
        }
        Native::MathRound => {
            let value = number_arg(vm, args, 0)?;
            if !value.is_finite() || value.fract() == 0.0 {
                return Ok(Value::number(value));
            }
            if (-0.5..0.0).contains(&value) {
                return Ok(Value::number(-0.0));
            }
            let floor = value.floor();
            Ok(Value::number(if value - floor >= 0.5 {
                floor + 1.0
            } else {
                floor
            }))
        }
        Native::MathPow => {
            let base = number_arg(vm, args, 0)?;
            let exponent = number_arg(vm, args, 1)?;
            Ok(Value::number(crate::ops::exponentiate(base, exponent)))
        }
        Native::MathTrunc => Ok(Value::number(number_arg(vm, args, 0)?.trunc())),
        Native::MathSign => {
            let value = number_arg(vm, args, 0)?;
            Ok(Value::number(if value == 0.0 || value.is_nan() {
                value
            } else if value > 0.0 {
                1.0
            } else {
                -1.0
            }))
        }
        Native::MathLog => Ok(Value::number(number_arg(vm, args, 0)?.ln())),
        Native::MathExp => Ok(Value::number(number_arg(vm, args, 0)?.exp())),
        Native::MathAcos => Ok(Value::number(number_arg(vm, args, 0)?.acos())),
        Native::MathAcosh => Ok(Value::number(number_arg(vm, args, 0)?.acosh())),
        Native::MathAsin => Ok(Value::number(number_arg(vm, args, 0)?.asin())),
        Native::MathAsinh => Ok(Value::number(number_arg(vm, args, 0)?.asinh())),
        Native::MathAtan => Ok(Value::number(number_arg(vm, args, 0)?.atan())),
        Native::MathAtanh => Ok(Value::number(atanh(number_arg(vm, args, 0)?))),
        Native::MathAtan2 => {
            let y = number_arg(vm, args, 0)?;
            let x = number_arg(vm, args, 1)?;
            Ok(Value::number(y.atan2(x)))
        }
        Native::MathCbrt => Ok(Value::number(number_arg(vm, args, 0)?.cbrt())),
        Native::MathCos => Ok(Value::number(number_arg(vm, args, 0)?.cos())),
        Native::MathCosh => Ok(Value::number(number_arg(vm, args, 0)?.cosh())),
        Native::MathExpm1 => Ok(Value::number(number_arg(vm, args, 0)?.exp_m1())),
        Native::MathLog1p => Ok(Value::number(number_arg(vm, args, 0)?.ln_1p())),
        Native::MathLog2 => Ok(Value::number(number_arg(vm, args, 0)?.log2())),
        Native::MathLog10 => Ok(Value::number(number_arg(vm, args, 0)?.log10())),
        Native::MathSin => Ok(Value::number(number_arg(vm, args, 0)?.sin())),
        Native::MathSinh => Ok(Value::number(number_arg(vm, args, 0)?.sinh())),
        Native::MathTan => Ok(Value::number(number_arg(vm, args, 0)?.tan())),
        Native::MathTanh => Ok(Value::number(number_arg(vm, args, 0)?.tanh())),
        Native::MathHypot => {
            // Every argument is coerced, in order, before any special case applies.
            let mut values = Vec::new();
            values
                .try_reserve_exact(args.len())
                .map_err(|_| Exn::OUT_OF_MEMORY)?;
            for index in 0..args.len() {
                values.push(number_arg(vm, args, index)?);
            }
            if values.iter().any(|value| value.is_infinite()) {
                return Ok(Value::number(f64::INFINITY));
            }
            if values.iter().any(|value| value.is_nan()) {
                return Ok(Value::number(f64::NAN));
            }
            let largest = values
                .iter()
                .fold(0.0_f64, |acc, value| acc.max(value.abs()));
            if largest == 0.0 {
                return Ok(Value::number(0.0));
            }
            let scaled: f64 = values
                .iter()
                .map(|value| {
                    let ratio = value / largest;
                    ratio * ratio
                })
                .sum();
            Ok(Value::number(scaled.sqrt() * largest))
        }
        Native::MathFround => Ok(Value::number(f64::from(number_arg(vm, args, 0)? as f32))),
        Native::MathImul => {
            let left = crate::string::to_int32(number_arg(vm, args, 0)?);
            let right = crate::string::to_int32(number_arg(vm, args, 1)?);
            Ok(Value::number(f64::from(left.wrapping_mul(right))))
        }
        Native::MathClz32 => {
            let bits = crate::string::to_uint32(number_arg(vm, args, 0)?);
            Ok(Value::number(f64::from(bits.leading_zeros())))
        }
        Native::ArrayConcat => {
            let object = array_receiver(vm, this)?;
            let result = species_array(vm, object, 0)?;
            let mut count = 0u64;
            for item in core::iter::once(object).chain(args.iter().copied()) {
                if !is_concat_spreadable(vm, item)? {
                    result.store(vm, count, item)?;
                    count += 1;
                    continue;
                }
                let length = array_like_length(vm, item)?;
                if count.saturating_add(length as u64) > MAX_SAFE_INTEGER_LENGTH {
                    return Err(vm.throw_error(
                        ErrorKind::Type,
                        "Array length exceeds the safe integer limit",
                    ));
                }
                count = result.append(vm, count, item, 0, length as u64)?;
            }
            result.set_length(vm, count)?;
            Ok(result.value())
        }
        Native::ArraySlice => {
            let object = array_receiver(vm, this)?;
            let length = array_index_length(vm, object)?;
            let start = relative_index(number_arg(vm, args, 0)?, length as usize) as u64;
            let end = if arg(args, 1) == Value::UNDEFINED {
                length
            } else {
                relative_index(number_arg(vm, args, 1)?, length as usize) as u64
            };
            let result = species_array(vm, object, end.saturating_sub(start))?;
            let count = result.append(vm, 0, object, start, end.max(start))?;
            result.set_length(vm, count)?;
            Ok(result.value())
        }
        Native::ArrayLastIndexOf => {
            let this = array_receiver(vm, this)?;
            let length = array_index_length(vm, this)?;
            if length == 0 {
                return Ok(Value::number(-1.0));
            }
            let needle = arg(args, 0);
            // fromIndex is coerced only when present; NaN means 0, as ToIntegerOrInfinity does.
            let from = if args.len() > 1 {
                let value = number_arg(vm, args, 1)?;
                crate::string::to_integer(value)
            } else {
                (length - 1) as f64
            };
            let start = if from >= 0.0 {
                from.min((length - 1) as f64)
            } else {
                length as f64 + from
            };
            if start < 0.0 {
                return Ok(Value::number(-1.0));
            }
            let mut index = start as u64;
            let mut work = Work::new();
            loop {
                let (first, found) = vm.search_run_back(this, needle, index + 1)?;
                if found {
                    return Ok(Value::number(first as f64));
                }
                if first == 0 {
                    break;
                }
                index = first - 1;
                work.add(vm, 1)?;
                if let Some(value) = present_element(vm, this, index)? {
                    if vm.strict_equals(value, needle)? {
                        work.finish(vm)?;
                        return Ok(Value::number(index as f64));
                    }
                }
                if index == 0 {
                    break;
                }
                index -= 1;
            }
            work.finish(vm)?;
            Ok(Value::number(-1.0))
        }
        Native::ArrayFind => array_find(vm, this, args, false, false),
        Native::ArrayFindIndex => array_find(vm, this, args, false, true),
        Native::ArrayFindLast => array_find(vm, this, args, true, false),
        Native::ArrayFindLastIndex => array_find(vm, this, args, true, true),
        Native::ArrayForEach => array_for_each(vm, this, args),
        Native::ArrayMap => array_map(vm, this, args),
        Native::ArrayFilter => array_filter(vm, this, args),
        Native::ArraySome => array_some_every(vm, this, args, false),
        Native::ArrayEvery => array_some_every(vm, this, args, true),
        Native::ArrayReduce => array_reduce(vm, this, args, false),
        Native::ArrayReduceRight => array_reduce(vm, this, args, true),
        Native::ArrayShift => array_shift(vm, this),
        Native::ArrayUnshift => array_unshift(vm, this, args),
        Native::ArrayReverse => array_reverse(vm, this),
        Native::ArraySplice => array_splice(vm, this, args),
        Native::ArraySort => array_sort(vm, this, args),
        Native::ArrayCopyWithin => array_copy_within(vm, this, args),
        Native::ArrayFlat => array_flat(vm, this, args),
        Native::ArrayFlatMap => array_flat_map(vm, this, args),
        Native::ArrayFrom => array_from(vm, this, args),
        Native::ArrayToSorted => array_to_sorted(vm, this, args),
        Native::ArrayToReversed => array_to_reversed(vm, this),
        Native::ArrayToSpliced => array_to_spliced(vm, this, args),
        Native::ArrayWith => array_with(vm, this, args),
        Native::MathRandom => Ok(Value::number(random_unit())),
        Native::MathF16Round => Ok(Value::number(round_to_f16(number_arg(vm, args, 0)?))),
        Native::MathSumPrecise => math_sum_precise(vm, args),
        Native::ObjectFromEntries => object_from_entries(vm, args),
        Native::ObjectGroupBy => object_group_by(vm, args),
        Native::MapGroupBy => map_group_by(vm, args),
        Native::ErrorCaptureStackTrace => {
            crate::stack_trace::capture(vm, arg(args, 0), arg(args, 1))
        }
        Native::ErrorLimitGet
        | Native::ErrorLimitSet
        | Native::ErrorPrepareGet
        | Native::ErrorPrepareSet => crate::stack_trace::setting(vm, native, this, arg(args, 0)),
        Native::CallSiteBuiltIn
        | Native::CallSiteIsConstructor
        | Native::CallSiteFileName
        | Native::CallSiteFunction
        | Native::CallSiteFunctionName
        | Native::CallSiteColumn
        | Native::CallSiteLine => crate::stack_trace::call_site(vm, native, this),
        Native::ErrorIsError => Ok(Value::bool(is_error(vm, arg(args, 0))?)),
        Native::SetPrototypeUnion => crate::collections::set_operation(
            vm,
            this,
            args,
            crate::collections::SetOperation::Union,
        ),
        Native::SetPrototypeIntersection => crate::collections::set_operation(
            vm,
            this,
            args,
            crate::collections::SetOperation::Intersection,
        ),
        Native::SetPrototypeDifference => crate::collections::set_operation(
            vm,
            this,
            args,
            crate::collections::SetOperation::Difference,
        ),
        Native::SetPrototypeSymmetricDifference => crate::collections::set_operation(
            vm,
            this,
            args,
            crate::collections::SetOperation::SymmetricDifference,
        ),
        Native::SetPrototypeIsSubsetOf => crate::collections::set_operation(
            vm,
            this,
            args,
            crate::collections::SetOperation::IsSubsetOf,
        ),
        Native::SetPrototypeIsSupersetOf => crate::collections::set_operation(
            vm,
            this,
            args,
            crate::collections::SetOperation::IsSupersetOf,
        ),
        Native::SetPrototypeIsDisjointFrom => crate::collections::set_operation(
            vm,
            this,
            args,
            crate::collections::SetOperation::IsDisjointFrom,
        ),
        Native::MapGetOrInsert => crate::collections::get_or_insert(vm, this, args, false, false),
        Native::MapGetOrInsertComputed => {
            crate::collections::get_or_insert(vm, this, args, true, false)
        }
        Native::WeakMapGetOrInsert => {
            crate::collections::get_or_insert(vm, this, args, false, true)
        }
        Native::WeakMapGetOrInsertComputed => {
            crate::collections::get_or_insert(vm, this, args, true, true)
        }
        Native::PromiseWithResolvers => crate::promise::with_resolvers(vm, this),
        Native::PromiseTry => crate::promise::try_call(vm, this, args),
        Native::PromiseCtor => {
            if !construct {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Promise constructor cannot be invoked without 'new'",
                ));
            }
            crate::promise::constructor(vm, args)
        }
        Native::PromiseThen => crate::promise::then(vm, this, args),
        Native::PromiseCatch => crate::promise::catch(vm, this, args),
        Native::PromiseFinally => crate::promise::finally(vm, this, args),
        Native::PromiseResolve => crate::promise::static_resolve(vm, this, arg(args, 0)),
        Native::PromiseReject => crate::promise::static_reject(vm, this, arg(args, 0)),
        Native::PromiseResolveFunction => crate::promise::resolving_function(vm, this, args, false),
        Native::PromiseRejectFunction => crate::promise::resolving_function(vm, this, args, true),
        Native::PromiseFinallyThen => crate::promise::finally_then(vm, args, false),
        Native::PromiseFinallyCatch => crate::promise::finally_then(vm, args, true),
        Native::PromiseValueThunk => Ok(arg(args, 0)),
        Native::PromiseThrower => Err(vm.throw_value(arg(args, 0))),
        Native::StringIterator => string_iterator(vm, this),
        Native::StringMatchAll => crate::regexp_builtins::string_match_all(vm, this, args),
        Native::RegExpSymbolMatchAll => crate::regexp_builtins::symbol_match_all(vm, this, args),
        Native::RegExpStringIteratorNext => crate::regexp_builtins::string_iterator_next(vm, this),
        Native::StringIteratorNext => {
            let step = string_iterator_step(vm, this);
            step_result(vm, step)
        }
        Native::ArrayToLocaleString => array_to_locale_string(vm, this, args),
        Native::ProxyCtor => {
            if !construct {
                return Err(vm.throw_error(ErrorKind::Type, "Constructor Proxy requires 'new'"));
            }
            crate::proxy::constructor(vm, args)
        }
        Native::ProxyRevocable => crate::proxy::revocable(vm, args),
        Native::ProxyRevoke => crate::proxy::revoke(vm, this),
        Native::GlobalEncodeUri => crate::uri::encode(vm, args, true),
        Native::GlobalEncodeUriComponent => crate::uri::encode(vm, args, false),
        Native::GlobalEscape => crate::uri::escape(vm, args),
        Native::GlobalUnescape => crate::uri::unescape(vm, args),
        Native::GlobalDecodeUri => crate::uri::decode(vm, args, true),
        Native::GlobalDecodeUriComponent => crate::uri::decode(vm, args, false),
        Native::ArrayFromAsync => crate::from_async::from_async(vm, this, args),
        Native::FromAsyncFulfilled => crate::from_async::fulfilled(vm, args),
        Native::FromAsyncRejected => crate::from_async::rejected(vm, args),
        Native::PromiseAll => {
            crate::promise::combinator(vm, this, args, crate::promise::Combinator::All)
        }
        Native::PromiseRace => {
            crate::promise::combinator(vm, this, args, crate::promise::Combinator::Race)
        }
        Native::PromiseAllSettled => {
            crate::promise::combinator(vm, this, args, crate::promise::Combinator::AllSettled)
        }
        Native::PromiseAny => {
            crate::promise::combinator(vm, this, args, crate::promise::Combinator::Any)
        }
        Native::PromiseAllKeyed => crate::promise::keyed_combinator(vm, this, args, false),
        Native::PromiseAllSettledKeyed => crate::promise::keyed_combinator(vm, this, args, true),
        Native::PromiseKeyedResult => crate::promise::keyed_result(vm, args),
        Native::PromiseAnyRejectElement => {
            crate::promise::element(vm, args, crate::promise::Element::AnyRejected)
        }
        Native::PromiseCapabilityExecutor => crate::promise::capability_executor(vm, args),
        Native::FunctionHasInstance => vm
            .ordinary_has_instance(this, arg(args, 0))
            .map(Value::bool),
        // `legacy_function` answers a read of `caller` or `arguments` on a non-strict function
        // before it gets here. Every call throws.
        Native::ThrowTypeError => Err(vm.throw_error(
            ErrorKind::Type,
            "'caller', 'callee', and 'arguments' properties may not be accessed",
        )),
        Native::PromiseAllElement => {
            crate::promise::element(vm, args, crate::promise::Element::All)
        }
        Native::PromiseAllSettledFulfilled => {
            crate::promise::element(vm, args, crate::promise::Element::Fulfilled)
        }
        Native::PromiseAllSettledRejected => {
            crate::promise::element(vm, args, crate::promise::Element::Rejected)
        }
        Native::AsyncGeneratorNext => {
            crate::async_generator::request(vm, this, crate::generator::Resume::Next, arg(args, 0))
        }
        Native::AsyncGeneratorReturn => crate::async_generator::request(
            vm,
            this,
            crate::generator::Resume::Return,
            arg(args, 0),
        ),
        Native::AsyncGeneratorThrow => {
            crate::async_generator::request(vm, this, crate::generator::Resume::Throw, arg(args, 0))
        }
        Native::AsyncGenReturnFulfilled => crate::async_generator::return_settled(vm, args, false),
        Native::AsyncGenReturnRejected => crate::async_generator::return_settled(vm, args, true),
        Native::AsyncGenResumeFulfilled => crate::async_generator::resume_settled(vm, args, false),
        Native::AsyncGenResumeRejected => crate::async_generator::resume_settled(vm, args, true),
        Native::AsyncFromSyncNext => crate::async_generator::from_sync_request(
            vm,
            this,
            crate::generator::Resume::Next,
            args.first().copied(),
        ),
        Native::AsyncFromSyncReturn => crate::async_generator::from_sync_request(
            vm,
            this,
            crate::generator::Resume::Return,
            args.first().copied(),
        ),
        Native::AsyncFromSyncThrow => crate::async_generator::from_sync_request(
            vm,
            this,
            crate::generator::Resume::Throw,
            args.first().copied(),
        ),
        Native::AsyncFromSyncClose => crate::async_generator::from_sync_close(vm, args),
        Native::AsyncFromSyncUnwrap => crate::async_generator::from_sync_unwrap(vm, args),
        Native::GeneratorNext => {
            vm.resume_generator(this, crate::generator::Resume::Next, arg(args, 0))
        }
        Native::GeneratorReturn => {
            vm.resume_generator(this, crate::generator::Resume::Return, arg(args, 0))
        }
        Native::GeneratorThrow => {
            vm.resume_generator(this, crate::generator::Resume::Throw, arg(args, 0))
        }
        Native::StringRaw => string_raw(vm, args),
        Native::StringNormalize => string_normalize(vm, this, args),
        Native::JsonParse => crate::json::parse_args(vm, args),
        Native::JsonStringify => crate::json::stringify_args(vm, args),
        Native::JsonRawJson => crate::json::raw_json(vm, args),
        Native::JsonIsRawJson => crate::json::is_raw_json(vm, args),
        Native::ReflectApply => {
            let target = arg(args, 0);
            if !vm.is_callable(target) {
                return Err(
                    vm.throw_error(ErrorKind::Type, "Reflect.apply target is not a function")
                );
            }
            let list = reflect_list(vm, arg(args, 2))?;
            vm.tail_call(target, arg(args, 1), &list)
        }
        Native::ReflectConstruct => {
            let target = arg(args, 0);
            if !vm.is_constructor(target) {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Reflect.construct target is not a constructor",
                ));
            }
            let new_target = if args.len() > 2 { arg(args, 2) } else { target };
            if !vm.is_constructor(new_target) {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Reflect.construct newTarget is not a constructor",
                ));
            }
            let list = reflect_list(vm, arg(args, 1))?;
            vm.construct_with_target(target, &list, new_target)
        }
        Native::ReflectDefineProperty => {
            let target = reflect_object(vm, arg(args, 0))?;
            let key = vm.property_key(arg(args, 1), true)?;
            let desc = to_property_descriptor(vm, arg(args, 2))?;
            Ok(Value::bool(vm.define_property(target, key, desc)?))
        }
        Native::ReflectDeleteProperty => {
            let target = reflect_object(vm, arg(args, 0))?;
            Ok(Value::bool(
                vm.delete_property(Value::object(target), arg(args, 1))?,
            ))
        }
        Native::ReflectGet => {
            let target = reflect_object(vm, arg(args, 0))?;
            let name = vm.coerce_property_key(arg(args, 1))?;
            let key = vm.lookup_key(name, target)?;
            let receiver = if args.len() > 2 {
                arg(args, 2)
            } else {
                Value::object(target)
            };
            match key {
                Key::Atom(atom) => vm.get_named_from(receiver, target, atom, None),
                // A numeric property key can name an accessor too. [[Get]] must pass the
                // explicit receiver through the entire prototype chain, not substitute
                // the target merely because the key is represented as an array index.
                _ => vm.get_with_receiver(target, key, receiver),
            }
        }
        Native::ReflectGetOwnPropertyDescriptor => {
            let target = reflect_object(vm, arg(args, 0))?;
            let name = vm.coerce_property_key(arg(args, 1))?;
            let key = vm.lookup_key(name, target)?;
            match own_descriptor(vm, target, key)? {
                Some(desc) => descriptor_object(vm, desc),
                None => Ok(Value::UNDEFINED),
            }
        }
        Native::ReflectGetPrototypeOf => {
            let target = reflect_object(vm, arg(args, 0))?;
            vm.prototype_of_object(target)
        }
        Native::ReflectHas => {
            let target = reflect_object(vm, arg(args, 0))?;
            vm.has_property_op(arg(args, 1), Value::object(target))
        }
        Native::ReflectOwnKeys => {
            let target = reflect_object(vm, arg(args, 0))?;
            let array = new_array(vm)?;
            for (index, key) in vm.own_keys(target)?.into_iter().enumerate() {
                vm.tick()?;
                let name = key_value(vm, key)?;
                store_element(vm, array, index as u32, name)?;
            }
            Ok(Value::object(array))
        }
        Native::ObjectGetOwnPropertySymbols => {
            let subject = arg(args, 0);
            if subject.is_nullish() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Cannot convert undefined or null to object",
                ));
            }
            let array = new_array(vm)?;
            if let Some(object) = subject.as_object() {
                let mut index = 0;
                for key in vm.own_keys(object)? {
                    vm.tick()?;
                    if let Key::Atom(atom) = key {
                        if vm.heap.atoms.is_symbol(atom) {
                            store_element(vm, array, index, Value::symbol(atom.0))?;
                            index += 1;
                        }
                    }
                }
            }
            Ok(Value::object(array))
        }
        Native::DateCtor => {
            if construct {
                let proto = vm.realm.date_proto;
                crate::date_builtins::construct(vm, args, proto)
            } else {
                crate::date_builtins::call_as_function(vm)
            }
        }
        Native::DateNow => Ok(Value::number(crate::date_builtins::now())),
        Native::DateParse => crate::date_builtins::parse_value(vm, args),
        Native::DateUtc => crate::date_builtins::utc(vm, args),
        Native::DateGetTime => crate::date_builtins::get_time(vm, this),
        Native::DateGetFullYear => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::Year)
        }
        Native::DateGetUtcFullYear => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::Year)
        }
        Native::DateGetMonth => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::Month)
        }
        Native::DateGetUtcMonth => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::Month)
        }
        Native::DateGetDate => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::Date)
        }
        Native::DateGetUtcDate => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::Date)
        }
        Native::DateGetDay => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::Weekday)
        }
        Native::DateGetUtcDay => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::Weekday)
        }
        Native::DateGetHours => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::Hours)
        }
        Native::DateGetUtcHours => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::Hours)
        }
        Native::DateGetMinutes => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::Minutes)
        }
        Native::DateGetUtcMinutes => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::Minutes)
        }
        Native::DateGetSeconds => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::Seconds)
        }
        Native::DateGetUtcSeconds => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::Seconds)
        }
        Native::DateGetMilliseconds => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::Milliseconds)
        }
        Native::DateGetUtcMilliseconds => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::Milliseconds)
        }
        Native::DateGetTimezoneOffset => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::Offset)
        }
        Native::DateGetYear => {
            crate::date_builtins::get(vm, this, crate::date_builtins::Field::LegacyYear)
        }
        Native::DateSetTime => crate::date_builtins::set_time(vm, this, args),
        Native::DateSetYear => crate::date_builtins::set_year(vm, this, args),
        Native::DateSetFullYear => {
            crate::date_builtins::set(vm, this, args, crate::date_builtins::SET_FULL_YEAR, true)
        }
        Native::DateSetUtcFullYear => {
            crate::date_builtins::set(vm, this, args, crate::date_builtins::SET_FULL_YEAR, true)
        }
        Native::DateSetMonth => {
            crate::date_builtins::set(vm, this, args, crate::date_builtins::SET_MONTH, false)
        }
        Native::DateSetUtcMonth => {
            crate::date_builtins::set(vm, this, args, crate::date_builtins::SET_MONTH, false)
        }
        Native::DateSetDate => {
            crate::date_builtins::set(vm, this, args, crate::date_builtins::SET_DATE, false)
        }
        Native::DateSetUtcDate => {
            crate::date_builtins::set(vm, this, args, crate::date_builtins::SET_DATE, false)
        }
        Native::DateSetHours => {
            crate::date_builtins::set(vm, this, args, crate::date_builtins::SET_HOURS, false)
        }
        Native::DateSetUtcHours => {
            crate::date_builtins::set(vm, this, args, crate::date_builtins::SET_HOURS, false)
        }
        Native::DateSetMinutes => {
            crate::date_builtins::set(vm, this, args, crate::date_builtins::SET_MINUTES, false)
        }
        Native::DateSetUtcMinutes => {
            crate::date_builtins::set(vm, this, args, crate::date_builtins::SET_MINUTES, false)
        }
        Native::DateSetSeconds => {
            crate::date_builtins::set(vm, this, args, crate::date_builtins::SET_SECONDS, false)
        }
        Native::DateSetUtcSeconds => {
            crate::date_builtins::set(vm, this, args, crate::date_builtins::SET_SECONDS, false)
        }
        Native::DateSetMilliseconds => crate::date_builtins::set(
            vm,
            this,
            args,
            crate::date_builtins::SET_MILLISECONDS,
            false,
        ),
        Native::DateSetUtcMilliseconds => crate::date_builtins::set(
            vm,
            this,
            args,
            crate::date_builtins::SET_MILLISECONDS,
            false,
        ),
        Native::DateToString => {
            crate::date_builtins::to_string(vm, this, crate::date_builtins::Format::Full)
        }
        Native::DateToDateString => {
            crate::date_builtins::to_string(vm, this, crate::date_builtins::Format::DateOnly)
        }
        Native::DateToTimeString => {
            crate::date_builtins::to_string(vm, this, crate::date_builtins::Format::TimeOnly)
        }
        Native::DateToIsoString => {
            crate::date_builtins::to_string(vm, this, crate::date_builtins::Format::Iso)
        }
        Native::DateToUtcString => {
            crate::date_builtins::to_string(vm, this, crate::date_builtins::Format::Utc)
        }
        Native::DateToJson => crate::date_builtins::to_json(vm, this),
        Native::DateToLocaleString => {
            let (format, defaults) = (
                crate::date_builtins::Format::Full,
                crate::intl::Defaults::All,
            );
            crate::date_builtins::to_locale_string(vm, this, args, format, defaults)
        }
        Native::DateToLocaleDateString => {
            let (format, defaults) = (
                crate::date_builtins::Format::DateOnly,
                crate::intl::Defaults::OnlyDate,
            );
            crate::date_builtins::to_locale_string(vm, this, args, format, defaults)
        }
        Native::DateToLocaleTimeString => {
            let (format, defaults) = (
                crate::date_builtins::Format::TimeOnly,
                crate::intl::Defaults::OnlyTime,
            );
            crate::date_builtins::to_locale_string(vm, this, args, format, defaults)
        }
        Native::DateToPrimitive => crate::date_builtins::to_primitive(vm, this, args),
        Native::ArrayValues => array_iterator(vm, this, 0),
        Native::ArrayKeys => array_iterator(vm, this, 1),
        Native::ArrayEntries => array_iterator(vm, this, 2),
        Native::ArrayIteratorNext => {
            let step = array_iterator_step(vm, this);
            step_result(vm, step)
        }
        Native::IteratorSelf => Ok(this),
        Native::RegExpCtor => {
            let proto = vm.realm.regexp_proto;
            let regexp = crate::regexp_builtins::constructor(vm, args, proto, construct)?;
            // RegExpAlloc enables the legacy features only for %RegExp% of this realm as newTarget.
            let new_target = vm.native_new_target;
            if construct && new_target != Value::object(vm.realm.regexp_ctor) {
                crate::regexp_builtins::disable_legacy_features(vm, regexp)?;
            }
            Ok(regexp)
        }
        Native::RegExpExec => crate::regexp_builtins::exec(vm, this, args),
        Native::RegExpTest => crate::regexp_builtins::test(vm, this, args),
        Native::RegExpEscape => crate::regexp_builtins::escape(vm, args),
        Native::RegExpCompile => crate::regexp_builtins::compile(vm, this, args),
        Native::RegExpLegacyInputSet => crate::regexp_builtins::legacy_input_set(vm, this, args),
        Native::RegExpLegacyInput
        | Native::RegExpLegacyLastMatch
        | Native::RegExpLegacyLastParen
        | Native::RegExpLegacyLeftContext
        | Native::RegExpLegacyRightContext
        | Native::RegExpLegacyParen1
        | Native::RegExpLegacyParen2
        | Native::RegExpLegacyParen3
        | Native::RegExpLegacyParen4
        | Native::RegExpLegacyParen5
        | Native::RegExpLegacyParen6
        | Native::RegExpLegacyParen7
        | Native::RegExpLegacyParen8
        | Native::RegExpLegacyParen9 => {
            let slot = match native {
                Native::RegExpLegacyInput => crate::regexp_builtins::LegacySlot::Input,
                Native::RegExpLegacyLastMatch => crate::regexp_builtins::LegacySlot::LastMatch,
                Native::RegExpLegacyLastParen => crate::regexp_builtins::LegacySlot::LastParen,
                Native::RegExpLegacyLeftContext => crate::regexp_builtins::LegacySlot::LeftContext,
                Native::RegExpLegacyRightContext => {
                    crate::regexp_builtins::LegacySlot::RightContext
                }
                paren => crate::regexp_builtins::LegacySlot::Paren(
                    (paren as u16 - Native::RegExpLegacyParen1 as u16) as u8,
                ),
            };
            crate::regexp_builtins::legacy_get(vm, this, slot)
        }
        Native::RegExpToString => crate::regexp_builtins::to_string(vm, this),
        Native::RegExpGetSource => crate::regexp_builtins::source(vm, this),
        Native::RegExpGetFlags => crate::regexp_builtins::flags_getter(vm, this),
        Native::RegExpGetGlobal => {
            crate::regexp_builtins::flag_getter(vm, this, FlagName::Global, "global")
        }
        Native::RegExpGetIgnoreCase => {
            crate::regexp_builtins::flag_getter(vm, this, FlagName::IgnoreCase, "ignoreCase")
        }
        Native::RegExpGetMultiline => {
            crate::regexp_builtins::flag_getter(vm, this, FlagName::Multiline, "multiline")
        }
        Native::RegExpGetDotAll => {
            crate::regexp_builtins::flag_getter(vm, this, FlagName::DotAll, "dotAll")
        }
        Native::RegExpGetUnicode => {
            crate::regexp_builtins::flag_getter(vm, this, FlagName::Unicode, "unicode")
        }
        Native::RegExpGetUnicodeSets => {
            crate::regexp_builtins::flag_getter(vm, this, FlagName::UnicodeSets, "unicodeSets")
        }
        Native::RegExpGetSticky => {
            crate::regexp_builtins::flag_getter(vm, this, FlagName::Sticky, "sticky")
        }
        Native::RegExpGetHasIndices => {
            crate::regexp_builtins::flag_getter(vm, this, FlagName::HasIndices, "hasIndices")
        }
        Native::RegExpSymbolMatch => crate::regexp_builtins::symbol_match(vm, this, args),
        Native::RegExpSymbolReplace => crate::regexp_builtins::symbol_replace(vm, this, args),
        Native::RegExpSymbolSearch => crate::regexp_builtins::symbol_search(vm, this, args),
        Native::RegExpSymbolSplit => crate::regexp_builtins::symbol_split(vm, this, args),
        Native::StringMatch => {
            crate::regexp_builtins::string_match_like(vm, this, args, names::MATCH, "match")
        }
        Native::StringSearch => {
            crate::regexp_builtins::string_match_like(vm, this, args, names::SEARCH, "search")
        }
        Native::StringReplace => crate::regexp_builtins::string_replace(vm, this, args, false),
        Native::StringReplaceAll => crate::regexp_builtins::string_replace(vm, this, args, true),
        Native::StringSplit => crate::regexp_builtins::string_split(vm, this, args),
        Native::ObjectProtoGet => {
            if this.is_nullish() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Cannot convert undefined or null to object",
                ));
            }
            let object = array_receiver(vm, this)?
                .as_object()
                .ok_or(Exn(&Failure::Internal("receiver object")))?;
            vm.prototype_of_object(object)
        }
        Native::ObjectProtoSet => {
            if this.is_nullish() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Object.prototype.__proto__ setter called on null or undefined",
                ));
            }
            let proto = arg(args, 0);
            if let (true, Some(object)) = (
                proto.is_null() || proto.as_object().is_some(),
                this.as_object(),
            ) {
                if vm.is_proxy(object) {
                    if !crate::proxy::set_prototype(vm, object, proto)? {
                        return Err(
                            vm.throw_error(ErrorKind::Type, "proxy setPrototypeOf returned false")
                        );
                    }
                    return Ok(Value::UNDEFINED);
                }
                if object == vm.realm.object_proto && vm.heap.object(object)?.proto() != proto {
                    return Err(vm.throw_error(
                        ErrorKind::Type,
                        "Immutable prototype object cannot change its prototype",
                    ));
                }
                // A non-extensible object keeps its prototype, so a change is refused.
                if vm.heap.object(object)?.non_extensible()
                    && vm.heap.object(object)?.proto() != proto
                {
                    return Err(vm.throw_error(ErrorKind::Type, "Object is not extensible"));
                }
                // A chain that would contain `object` again is refused.
                let mut current = proto.as_object();
                while let Some(handle) = current {
                    if handle == object {
                        return Err(vm.throw_error(ErrorKind::Type, "Cyclic __proto__ value"));
                    }
                    current = vm.heap.object(handle)?.proto().as_object();
                }
                vm.heap.object_mut(object)?.set_proto(proto);
            }
            Ok(Value::UNDEFINED)
        }
        Native::ObjectDefineGetter | Native::ObjectDefineSetter => {
            let object = array_receiver(vm, this)?
                .as_object()
                .ok_or(Exn(&Failure::Internal("receiver object")))?;
            let function = arg(args, 1);
            if !vm.is_callable(function) {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Object.prototype.__defineGetter__ expects a function",
                ));
            }
            let key = vm.property_key(arg(args, 0), true)?;
            let mut desc = PropertyDescriptor {
                enumerable: Some(true),
                configurable: Some(true),
                ..PropertyDescriptor::default()
            };
            if native == Native::ObjectDefineGetter {
                desc.get = Some(function);
            } else {
                desc.set = Some(function);
            }
            if !vm.define_property(object, key, desc)? {
                return Err(vm.throw_error(ErrorKind::Type, "Cannot redefine property"));
            }
            Ok(Value::UNDEFINED)
        }
        Native::ObjectLookupGetter | Native::ObjectLookupSetter => {
            let mut current = array_receiver(vm, this)?.as_object();
            let name = vm.coerce_property_key(arg(args, 0))?;
            let key = match current {
                Some(object) => vm.lookup_key(name, object)?,
                None => vm.property_key(name, false)?,
            };
            while let Some(handle) = current {
                if let Some(desc) = own_descriptor(vm, handle, key)? {
                    if !desc.is_accessor() {
                        return Ok(Value::UNDEFINED);
                    }
                    let found = if native == Native::ObjectLookupGetter {
                        desc.get
                    } else {
                        desc.set
                    };
                    return Ok(found.unwrap_or(Value::UNDEFINED));
                }
                current = vm.prototype_of_object(handle)?.as_object();
            }
            Ok(Value::UNDEFINED)
        }
        Native::FunctionToString => {
            if !vm.is_callable(this) {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Function.prototype.toString requires that 'this' be a Function",
                ));
            }
            // A function compiled from source shows its source text (ECMA-262 20.2.3.5 step 2).
            let code =
                this.as_object()
                    .and_then(|object| match vm.heap.object(object).map(|r| r.kind) {
                        Ok(Kind::Closure { code, .. }) => {
                            vm.codes.get(code as usize).map(Rc::clone)
                        }
                        _ => None,
                    });
            let source = code.as_ref().and_then(|code| code.source.as_ref());
            if let Some(text) = source.and_then(FunctionSource::text) {
                return vm.text_value(text);
            }
            // Any other function shows the native form, whose name must be a PropertyName
            // (ECMA-262 20.2.3.5 NativeFunction).
            let name = vm.get_named_uncached(this, names::NAME)?;
            let mut units: Vec<u16> = "function ".encode_utf16().collect();
            if name.as_string().is_some() {
                let text = vm.coerce_js_string(name)?.to_rust_string();
                if native_function_name(&text) {
                    units.extend(text.encode_utf16());
                }
            }
            units.extend("() { [native code] }".encode_utf16());
            vm.units_value(&units)
        }
        Native::ArrayGetSpecies => Ok(this),
        Native::TypedArrayAt => crate::typed_array_methods::at(vm, this, args),
        Native::TypedArrayCopyWithin => crate::typed_array_methods::copy_within(vm, this, args),
        Native::TypedArrayEntries => crate::builtins::typed_array_iterator(vm, this, 2),
        Native::TypedArrayEvery => crate::typed_array_methods::every(vm, this, args),
        Native::TypedArrayFill => crate::typed_array_methods::fill(vm, this, args),
        Native::TypedArrayFilter => crate::typed_array_methods::filter(vm, this, args),
        Native::TypedArrayFind => crate::typed_array_methods::find(vm, this, args),
        Native::TypedArrayFindIndex => crate::typed_array_methods::find_index(vm, this, args),
        Native::TypedArrayFindLast => crate::typed_array_methods::find_last(vm, this, args),
        Native::TypedArrayFindLastIndex => {
            crate::typed_array_methods::find_last_index(vm, this, args)
        }
        Native::TypedArrayForEach => crate::typed_array_methods::for_each(vm, this, args),
        Native::TypedArrayIncludes => crate::typed_array_methods::includes(vm, this, args),
        Native::TypedArrayIndexOf => crate::typed_array_methods::index_of(vm, this, args),
        Native::TypedArrayJoin => crate::typed_array_methods::join(vm, this, args),
        Native::TypedArrayKeys => crate::builtins::typed_array_iterator(vm, this, 1),
        Native::TypedArrayLastIndexOf => crate::typed_array_methods::last_index_of(vm, this, args),
        Native::TypedArrayMap => crate::typed_array_methods::map(vm, this, args),
        Native::TypedArrayReduce => crate::typed_array_methods::reduce(vm, this, args),
        Native::TypedArrayReduceRight => crate::typed_array_methods::reduce_right(vm, this, args),
        Native::TypedArrayReverse => crate::typed_array_methods::reverse(vm, this),
        Native::TypedArraySet => crate::typed_array_methods::set(vm, this, args),
        Native::TypedArraySlice => crate::typed_array_methods::slice(vm, this, args),
        Native::TypedArraySome => crate::typed_array_methods::some(vm, this, args),
        Native::TypedArraySort => crate::typed_array_methods::sort(vm, this, args),
        Native::TypedArraySubarray => crate::typed_array_methods::subarray(vm, this, args),
        Native::TypedArrayToLocaleString => {
            crate::typed_array_methods::to_locale_string(vm, this, args)
        }
        Native::TypedArrayToReversed => crate::typed_array_methods::to_reversed(vm, this),
        Native::TypedArrayToSorted => crate::typed_array_methods::to_sorted(vm, this, args),
        Native::TypedArrayWith => crate::typed_array_methods::with(vm, this, args),
        Native::TypedArrayValues => crate::builtins::typed_array_iterator(vm, this, 0),
        Native::TypedArrayFrom => crate::typed_array_methods::from(vm, this, args),
        Native::TypedArrayOf => crate::typed_array_methods::of(vm, this, args),
        Native::ArrayBufferSlice => crate::typed_array_builtins::array_buffer_slice(vm, this, args),
        Native::ArrayBufferResize => {
            crate::typed_array_builtins::array_buffer_resize(vm, this, args)
        }
        Native::ArrayBufferTransfer => crate::typed_array_builtins::array_buffer_transfer(
            vm,
            this,
            args,
            crate::typed_array_builtins::TransferMode::PreserveResizability,
        ),
        Native::ArrayBufferTransferToFixedLength => {
            crate::typed_array_builtins::array_buffer_transfer(
                vm,
                this,
                args,
                crate::typed_array_builtins::TransferMode::FixedLength,
            )
        }
        Native::ModuleAsyncFulfilled => crate::module::async_fulfilled(vm, this),
        Native::ModuleAsyncRejected => crate::module::async_rejected(vm, this, args),
        Native::DynamicImportFulfilled => crate::module::import_fulfilled(vm, this, args),
        Native::DynamicImportDeferStep => crate::module::import_defer_step(vm, this, args),
        Native::DynamicImportRejected => crate::module::import_rejected(vm, args),
        Native::DynamicImportLink => crate::module::import_link(vm, this, args),
        Native::ArrayBufferTransferToImmutable => {
            crate::typed_array_builtins::array_buffer_transfer(
                vm,
                this,
                args,
                crate::typed_array_builtins::TransferMode::Immutable,
            )
        }
        Native::ArrayBufferSliceToImmutable => {
            crate::typed_array_builtins::array_buffer_slice_to_immutable(vm, this, args)
        }
        Native::ArrayBufferImmutable => {
            crate::typed_array_builtins::array_buffer_immutable(vm, this)
        }
        Native::ArrayBufferCtor => {
            crate::typed_array_builtins::array_buffer_constructor(vm, args, construct)
        }
        Native::ArrayBufferIsView => crate::typed_array_builtins::array_buffer_is_view(vm, args),
        Native::ArrayBufferByteLength => {
            crate::typed_array_builtins::array_buffer_byte_length(vm, this)
        }
        Native::ArrayBufferMaxByteLength => {
            crate::typed_array_builtins::array_buffer_max_byte_length(vm, this)
        }
        Native::ArrayBufferResizable => {
            crate::typed_array_builtins::array_buffer_resizable(vm, this)
        }
        Native::ArrayBufferDetached => crate::typed_array_builtins::array_buffer_detached(vm, this),
        Native::ArrayBufferSpecies => Ok(this),
        Native::TypedArrayAbstractCtor => crate::typed_array_builtins::abstract_constructor(vm),
        Native::AbstractModuleSourceCtor => Err(vm.throw_error(
            ErrorKind::Type,
            "AbstractModuleSource is not directly constructable",
        )),
        Native::AbstractModuleSourceToStringTag => crate::module::module_source_class(vm, this),
        Native::DecoratorAddElement => crate::decorators::add_element(vm, args),
        Native::DecoratorDecorateElements => crate::decorators::decorate_elements(vm, args),
        Native::DecoratorDecorateClass => crate::decorators::decorate_class(vm, args),
        Native::DecoratorRunInitializers => crate::decorators::run_initializers(vm, args),
        Native::DecoratorInitializeField => crate::decorators::initialize_field(vm, args),
        Native::DecoratorRunFieldInitializers => {
            crate::decorators::run_field_initializers(vm, args)
        }
        Native::DecoratorAccessGet => crate::decorators::access_get(vm, args),
        Native::DecoratorAccessSet => crate::decorators::access_set(vm, args),
        Native::DecoratorAccessHas => crate::decorators::access_has(vm, args),
        Native::DecoratorAddInitializer => crate::decorators::add_initializer(vm, args),
        Native::TypedArraySpecies => Ok(this),
        Native::TypedArrayBuffer => crate::typed_array_builtins::typed_array_buffer(vm, this),
        Native::TypedArrayByteLength => {
            crate::typed_array_builtins::typed_array_byte_length(vm, this)
        }
        Native::TypedArrayByteOffset => {
            crate::typed_array_builtins::typed_array_byte_offset(vm, this)
        }
        Native::TypedArrayLength => crate::typed_array_builtins::typed_array_length(vm, this),
        Native::TypedArrayToStringTag => {
            crate::typed_array_builtins::typed_array_to_string_tag(vm, this)
        }
        Native::Int8ArrayCtor => crate::typed_array_builtins::typed_array_constructor(
            vm,
            args,
            construct,
            crate::typed_array::Element::Int8,
        ),
        Native::Uint8ArrayCtor => crate::typed_array_builtins::typed_array_constructor(
            vm,
            args,
            construct,
            crate::typed_array::Element::Uint8,
        ),
        Native::Uint8ArrayFromBase64 => crate::uint8_coding::from_base64_method(vm, args),
        Native::Uint8ArrayFromHex => crate::uint8_coding::from_hex_method(vm, args),
        Native::Uint8ArrayToBase64 => crate::uint8_coding::to_base64(vm, this, args),
        Native::Uint8ArrayToHex => crate::uint8_coding::to_hex(vm, this),
        Native::Uint8ArraySetFromBase64 => crate::uint8_coding::set_from_base64(vm, this, args),
        Native::Uint8ArraySetFromHex => crate::uint8_coding::set_from_hex(vm, this, args),
        Native::Uint8ClampedArrayCtor => crate::typed_array_builtins::typed_array_constructor(
            vm,
            args,
            construct,
            crate::typed_array::Element::Uint8Clamped,
        ),
        Native::Int16ArrayCtor => crate::typed_array_builtins::typed_array_constructor(
            vm,
            args,
            construct,
            crate::typed_array::Element::Int16,
        ),
        Native::Uint16ArrayCtor => crate::typed_array_builtins::typed_array_constructor(
            vm,
            args,
            construct,
            crate::typed_array::Element::Uint16,
        ),
        Native::Int32ArrayCtor => crate::typed_array_builtins::typed_array_constructor(
            vm,
            args,
            construct,
            crate::typed_array::Element::Int32,
        ),
        Native::Uint32ArrayCtor => crate::typed_array_builtins::typed_array_constructor(
            vm,
            args,
            construct,
            crate::typed_array::Element::Uint32,
        ),
        Native::Float16ArrayCtor => crate::typed_array_builtins::typed_array_constructor(
            vm,
            args,
            construct,
            crate::typed_array::Element::Float16,
        ),
        Native::Float32ArrayCtor => crate::typed_array_builtins::typed_array_constructor(
            vm,
            args,
            construct,
            crate::typed_array::Element::Float32,
        ),
        Native::Float64ArrayCtor => crate::typed_array_builtins::typed_array_constructor(
            vm,
            args,
            construct,
            crate::typed_array::Element::Float64,
        ),
        Native::BigInt64ArrayCtor => crate::typed_array_builtins::typed_array_constructor(
            vm,
            args,
            construct,
            crate::typed_array::Element::BigInt64,
        ),
        Native::BigUint64ArrayCtor => crate::typed_array_builtins::typed_array_constructor(
            vm,
            args,
            construct,
            crate::typed_array::Element::BigUint64,
        ),
        Native::BigIntCtor => {
            if construct {
                return Err(vm.throw_error(ErrorKind::Type, "BigInt is not a constructor"));
            }
            crate::bigint_builtins::constructor(vm, args)
        }
        Native::BigIntAsIntN => crate::bigint_builtins::as_int_n(vm, args, true),
        Native::BigIntAsUintN => crate::bigint_builtins::as_int_n(vm, args, false),
        Native::BigIntToString => crate::bigint_builtins::to_string(vm, this, args),
        Native::BigIntToLocaleString => crate::bigint_builtins::to_locale_string(vm, this, args),
        Native::BigIntValueOf => crate::bigint_builtins::value_of(vm, this),
        Native::IteratorCtor => crate::iterator_helpers::constructor(vm, construct),
        Native::IteratorFrom => crate::iterator_helpers::from(vm, args),
        Native::IteratorConcat => crate::iterator_helpers::concat(vm, args),
        Native::IteratorZip => crate::iterator_helpers::zip(vm, args, false),
        Native::IteratorZipKeyed => crate::iterator_helpers::zip(vm, args, true),
        Native::DisposableStackCtor => {
            crate::disposable::constructor(vm, construct, crate::disposable::SYNC)
        }
        Native::DisposableStackUse => {
            crate::disposable::use_value(vm, this, args, crate::disposable::SYNC)
        }
        Native::DisposableStackAdopt => {
            crate::disposable::adopt(vm, this, args, crate::disposable::SYNC)
        }
        Native::DisposableStackDefer => {
            crate::disposable::defer(vm, this, args, crate::disposable::SYNC)
        }
        Native::DisposableStackDispose => crate::disposable::dispose(vm, this),
        Native::DisposableStackMove => {
            crate::disposable::move_stack(vm, this, crate::disposable::SYNC)
        }
        Native::DisposableStackDisposed => {
            crate::disposable::disposed(vm, this, crate::disposable::SYNC)
        }
        Native::AsyncDisposableStackCtor => {
            crate::disposable::constructor(vm, construct, crate::disposable::ASYNC)
        }
        Native::AsyncDisposableStackUse => {
            crate::disposable::use_value(vm, this, args, crate::disposable::ASYNC)
        }
        Native::AsyncDisposableStackAdopt => {
            crate::disposable::adopt(vm, this, args, crate::disposable::ASYNC)
        }
        Native::AsyncDisposableStackDefer => {
            crate::disposable::defer(vm, this, args, crate::disposable::ASYNC)
        }
        Native::AsyncDisposableStackDisposeAsync => crate::disposable::dispose_async(vm, this),
        Native::AsyncDisposableStackMove => {
            crate::disposable::move_stack(vm, this, crate::disposable::ASYNC)
        }
        Native::AsyncDisposableStackDisposed => {
            crate::disposable::disposed(vm, this, crate::disposable::ASYNC)
        }
        Native::AsyncDisposeFulfilled => crate::disposable::async_dispose_fulfilled(vm, args),
        Native::AsyncDisposeRejected => crate::disposable::async_dispose_rejected(vm, args),
        Native::SuppressedErrorCtor => {
            let new_target = vm.native_new_target;
            crate::disposable::suppressed_error_ctor(vm, args, new_target)
        }
        Native::IteratorCtorGet => crate::iterator_helpers::constructor_get(vm),
        Native::IteratorCtorSet => {
            crate::iterator_helpers::constructor_set(vm, this, arg(args, 0))?;
            Ok(Value::UNDEFINED)
        }
        Native::IteratorMap => crate::iterator_helpers::map(vm, this, args),
        Native::IteratorFilter => crate::iterator_helpers::filter(vm, this, args),
        Native::IteratorTake => crate::iterator_helpers::take(vm, this, args),
        Native::IteratorDrop => crate::iterator_helpers::drop_items(vm, this, args),
        Native::IteratorFlatMap => crate::iterator_helpers::flat_map(vm, this, args),
        Native::IteratorReduce => crate::iterator_helpers::reduce(vm, this, args),
        Native::IteratorToArray => crate::iterator_helpers::to_array(vm, this),
        Native::IteratorForEach => crate::iterator_helpers::for_each(vm, this, args),
        Native::IteratorSome => crate::iterator_helpers::some(vm, this, args),
        Native::IteratorEvery => crate::iterator_helpers::every(vm, this, args),
        Native::IteratorFind => crate::iterator_helpers::find(vm, this, args),
        Native::IteratorHelperNext => crate::iterator_helpers::helper_next(vm, this),
        Native::IteratorHelperReturn => crate::iterator_helpers::helper_return(vm, this),
        Native::IteratorWrapNext => crate::iterator_helpers::wrap_next(vm, this),
        Native::IteratorWrapReturn => crate::iterator_helpers::wrap_return(vm, this),
        Native::IteratorJoin => crate::iterator_helpers::join(vm, this, args),
        Native::IteratorIncludes => crate::iterator_helpers::includes(vm, this, args),
        Native::IteratorChunks => crate::iterator_helpers::chunks(vm, this, args),
        Native::IteratorWindows => crate::iterator_helpers::windows(vm, this, args),
        Native::IteratorDispose => crate::iterator_helpers::dispose(vm, this),
        Native::AsyncIteratorDispose => crate::iterator_helpers::async_dispose(vm, this),
        Native::AtomicsAdd => {
            crate::atomics::read_modify_write(vm, args, crate::atomics::Operation::Add)
        }
        Native::AtomicsAnd => {
            crate::atomics::read_modify_write(vm, args, crate::atomics::Operation::And)
        }
        Native::AtomicsExchange => {
            crate::atomics::read_modify_write(vm, args, crate::atomics::Operation::Exchange)
        }
        Native::AtomicsOr => {
            crate::atomics::read_modify_write(vm, args, crate::atomics::Operation::Or)
        }
        Native::AtomicsSub => {
            crate::atomics::read_modify_write(vm, args, crate::atomics::Operation::Sub)
        }
        Native::AtomicsXor => {
            crate::atomics::read_modify_write(vm, args, crate::atomics::Operation::Xor)
        }
        Native::AtomicsCompareExchange => crate::atomics::compare_exchange(vm, args),
        Native::AtomicsIsLockFree => crate::atomics::is_lock_free(vm, args),
        Native::AtomicsLoad => crate::atomics::load(vm, args),
        Native::AtomicsStore => crate::atomics::store(vm, args),
        Native::AtomicsWait => crate::atomics::wait(vm, args),
        Native::AtomicsNotify => crate::atomics::notify(vm, args),
        Native::AtomicsPause => crate::atomics::pause(vm, args),
        Native::AtomicsWaitAsync => crate::atomics::wait_async(vm, args),
        Native::IteratorTagGet => vm.alloc_string_value(JsStr::from_str_lossless("Iterator")),
        Native::IteratorTagSet => {
            // SetterThatIgnoresPrototypeProperties: the prototype itself cannot be written, and
            // any other object gets its own property.
            let Some(object) = this.as_object() else {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Iterator.prototype[Symbol.toStringTag] setter called on non-object",
                ));
            };
            if object == vm.realm.iterator_proto {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Cannot assign to the Iterator prototype's toStringTag",
                ));
            }
            let value = arg(args, 0);
            if own_descriptor(vm, object, Key::Atom(names::TO_STRING_TAG))?.is_some() {
                vm.set_named_throwing(this, names::TO_STRING_TAG, value)?;
            } else if !vm.define_property(
                object,
                Key::Atom(names::TO_STRING_TAG),
                data_descriptor(value, ATTR_DEFAULT),
            )? {
                return Err(vm.throw_error(ErrorKind::Type, "Cannot define toStringTag"));
            }
            Ok(Value::UNDEFINED)
        }
        Native::MapCtor => {
            crate::collections::construct(vm, args, construct, crate::collections::MAP)
        }
        Native::SetCtor => {
            crate::collections::construct(vm, args, construct, crate::collections::SET)
        }
        Native::SharedArrayBufferCtor => {
            crate::typed_array_builtins::shared_array_buffer_constructor(vm, args, construct)
        }
        Native::SharedArrayBufferByteLength => {
            crate::typed_array_builtins::shared_byte_length(vm, this)
        }
        Native::SharedArrayBufferGrowable => crate::typed_array_builtins::shared_growable(vm, this),
        Native::SharedArrayBufferMaxByteLength => {
            crate::typed_array_builtins::shared_max_byte_length(vm, this)
        }
        Native::SharedArrayBufferGrow => crate::typed_array_builtins::shared_grow(vm, this, args),
        Native::SharedArrayBufferSlice => crate::typed_array_builtins::shared_slice(vm, this, args),
        Native::DataViewCtor => crate::data_view::construct(vm, args, construct),
        Native::DataViewBuffer => crate::data_view::buffer(vm, this),
        Native::DataViewByteLength => crate::data_view::byte_length(vm, this),
        Native::DataViewByteOffset => crate::data_view::byte_offset(vm, this),
        Native::DataViewGetInt8 => {
            crate::data_view::get(vm, this, args, crate::typed_array::Element::Int8)
        }
        Native::DataViewGetUint8 => {
            crate::data_view::get(vm, this, args, crate::typed_array::Element::Uint8)
        }
        Native::DataViewGetInt16 => {
            crate::data_view::get(vm, this, args, crate::typed_array::Element::Int16)
        }
        Native::DataViewGetUint16 => {
            crate::data_view::get(vm, this, args, crate::typed_array::Element::Uint16)
        }
        Native::DataViewGetInt32 => {
            crate::data_view::get(vm, this, args, crate::typed_array::Element::Int32)
        }
        Native::DataViewGetUint32 => {
            crate::data_view::get(vm, this, args, crate::typed_array::Element::Uint32)
        }
        Native::DataViewGetFloat16 => {
            crate::data_view::get(vm, this, args, crate::typed_array::Element::Float16)
        }
        Native::DataViewGetFloat32 => {
            crate::data_view::get(vm, this, args, crate::typed_array::Element::Float32)
        }
        Native::DataViewGetFloat64 => {
            crate::data_view::get(vm, this, args, crate::typed_array::Element::Float64)
        }
        Native::DataViewGetBigInt64 => {
            crate::data_view::get(vm, this, args, crate::typed_array::Element::BigInt64)
        }
        Native::DataViewGetBigUint64 => {
            crate::data_view::get(vm, this, args, crate::typed_array::Element::BigUint64)
        }
        Native::DataViewSetInt8 => {
            crate::data_view::set(vm, this, args, crate::typed_array::Element::Int8)
        }
        Native::DataViewSetUint8 => {
            crate::data_view::set(vm, this, args, crate::typed_array::Element::Uint8)
        }
        Native::DataViewSetInt16 => {
            crate::data_view::set(vm, this, args, crate::typed_array::Element::Int16)
        }
        Native::DataViewSetUint16 => {
            crate::data_view::set(vm, this, args, crate::typed_array::Element::Uint16)
        }
        Native::DataViewSetInt32 => {
            crate::data_view::set(vm, this, args, crate::typed_array::Element::Int32)
        }
        Native::DataViewSetUint32 => {
            crate::data_view::set(vm, this, args, crate::typed_array::Element::Uint32)
        }
        Native::DataViewSetFloat16 => {
            crate::data_view::set(vm, this, args, crate::typed_array::Element::Float16)
        }
        Native::DataViewSetFloat32 => {
            crate::data_view::set(vm, this, args, crate::typed_array::Element::Float32)
        }
        Native::DataViewSetFloat64 => {
            crate::data_view::set(vm, this, args, crate::typed_array::Element::Float64)
        }
        Native::DataViewSetBigInt64 => {
            crate::data_view::set(vm, this, args, crate::typed_array::Element::BigInt64)
        }
        Native::DataViewSetBigUint64 => {
            crate::data_view::set(vm, this, args, crate::typed_array::Element::BigUint64)
        }
        Native::WeakRefCtor => crate::weak_refs::weak_ref_construct(vm, args, construct),
        Native::ShadowRealmCtor => crate::shadow_realm::construct(vm, construct),
        Native::ShadowRealmEvaluate => crate::shadow_realm::evaluate(vm, this, arg(args, 0)),
        Native::ShadowRealmImportValue => {
            crate::shadow_realm::import_value(vm, this, arg(args, 0), arg(args, 1))
        }
        Native::ShadowRealmImportFulfilled => crate::shadow_realm::import_fulfilled(vm, args),
        Native::WeakRefDeref => crate::weak_refs::weak_ref_deref(vm, this),
        Native::FinalizationRegistryCtor => {
            crate::weak_refs::registry_construct(vm, args, construct)
        }
        Native::FinalizationRegistryRegister => crate::weak_refs::registry_register(vm, this, args),
        Native::FinalizationRegistryUnregister => {
            crate::weak_refs::registry_unregister(vm, this, args)
        }
        Native::AggregateErrorCtor => {
            let proto = vm.realm.aggregate_error_proto;
            let error = create_error(vm, proto, arg(args, 1), arg(args, 2))?;
            let errors = crate::weak_refs::aggregate_errors(vm, arg(args, 0))?;
            if let Some(object) = error.as_object() {
                let key = vm.heap.intern_str("errors")?;
                vm.heap.add_property_with(
                    object,
                    key,
                    errors,
                    ATTR_WRITABLE | ATTR_CONFIGURABLE,
                )?;
            }
            Ok(error)
        }
        Native::WeakMapCtor => {
            crate::collections::construct(vm, args, construct, crate::collections::WEAK_MAP)
        }
        Native::WeakSetCtor => {
            crate::collections::construct(vm, args, construct, crate::collections::WEAK_SET)
        }
        Native::MapGet => crate::collections::get(
            vm,
            this,
            args,
            &[crate::collections::MAP],
            "Map.prototype.get",
        ),
        Native::MapSet => crate::collections::set(
            vm,
            this,
            args,
            &[crate::collections::MAP],
            "Map.prototype.set",
        ),
        Native::MapHas => crate::collections::has(
            vm,
            this,
            args,
            &[crate::collections::MAP],
            "Map.prototype.has",
        ),
        Native::MapDelete => crate::collections::delete(
            vm,
            this,
            args,
            &[crate::collections::MAP],
            "Map.prototype.delete",
        ),
        Native::MapClear => crate::collections::clear_collection(
            vm,
            this,
            &[crate::collections::MAP],
            "Map.prototype.clear",
        ),
        Native::MapForEach => crate::collections::for_each(
            vm,
            this,
            args,
            &[crate::collections::MAP],
            "Map.prototype.forEach",
        ),
        Native::MapKeys => {
            let proto = vm.realm.map_iterator_proto;
            crate::collections::iterator(
                vm,
                this,
                &[crate::collections::MAP],
                "Map.prototype.keys",
                crate::collections::ITER_KEYS,
                proto,
            )
        }
        Native::MapValues => {
            let proto = vm.realm.map_iterator_proto;
            crate::collections::iterator(
                vm,
                this,
                &[crate::collections::MAP],
                "Map.prototype.values",
                crate::collections::ITER_VALUES,
                proto,
            )
        }
        Native::MapEntries => {
            let proto = vm.realm.map_iterator_proto;
            crate::collections::iterator(
                vm,
                this,
                &[crate::collections::MAP],
                "Map.prototype.entries",
                crate::collections::ITER_ENTRIES,
                proto,
            )
        }
        Native::MapSize => {
            crate::collections::size(vm, this, &[crate::collections::MAP], "Map.prototype.size")
        }
        Native::SetAdd => crate::collections::add(
            vm,
            this,
            args,
            &[crate::collections::SET],
            "Set.prototype.add",
        ),
        Native::SetHas => crate::collections::has(
            vm,
            this,
            args,
            &[crate::collections::SET],
            "Set.prototype.has",
        ),
        Native::SetDelete => crate::collections::delete(
            vm,
            this,
            args,
            &[crate::collections::SET],
            "Set.prototype.delete",
        ),
        Native::SetClear => crate::collections::clear_collection(
            vm,
            this,
            &[crate::collections::SET],
            "Set.prototype.clear",
        ),
        Native::SetForEach => crate::collections::for_each(
            vm,
            this,
            args,
            &[crate::collections::SET],
            "Set.prototype.forEach",
        ),
        Native::SetValues => {
            let proto = vm.realm.set_iterator_proto;
            crate::collections::iterator(
                vm,
                this,
                &[crate::collections::SET],
                "Set.prototype.values",
                crate::collections::ITER_KEYS,
                proto,
            )
        }
        Native::SetEntries => {
            let proto = vm.realm.set_iterator_proto;
            crate::collections::iterator(
                vm,
                this,
                &[crate::collections::SET],
                "Set.prototype.entries",
                crate::collections::ITER_ENTRIES,
                proto,
            )
        }
        Native::SetSize => {
            crate::collections::size(vm, this, &[crate::collections::SET], "Set.prototype.size")
        }
        Native::WeakMapGet => crate::collections::get(
            vm,
            this,
            args,
            &[crate::collections::WEAK_MAP],
            "WeakMap.prototype.get",
        ),
        Native::WeakMapSet => crate::collections::set(
            vm,
            this,
            args,
            &[crate::collections::WEAK_MAP],
            "WeakMap.prototype.set",
        ),
        Native::WeakMapHas => crate::collections::has(
            vm,
            this,
            args,
            &[crate::collections::WEAK_MAP],
            "WeakMap.prototype.has",
        ),
        Native::WeakMapDelete => crate::collections::delete(
            vm,
            this,
            args,
            &[crate::collections::WEAK_MAP],
            "WeakMap.prototype.delete",
        ),
        Native::WeakSetAdd => crate::collections::add(
            vm,
            this,
            args,
            &[crate::collections::WEAK_SET],
            "WeakSet.prototype.add",
        ),
        Native::WeakSetHas => crate::collections::has(
            vm,
            this,
            args,
            &[crate::collections::WEAK_SET],
            "WeakSet.prototype.has",
        ),
        Native::WeakSetDelete => crate::collections::delete(
            vm,
            this,
            args,
            &[crate::collections::WEAK_SET],
            "WeakSet.prototype.delete",
        ),
        Native::MapIteratorNext => {
            let step = crate::collections::iterator_step(vm, this, OVER_MAP);
            step_result(vm, step)
        }
        Native::SetIteratorNext => {
            let step = crate::collections::iterator_step(vm, this, OVER_SET);
            step_result(vm, step)
        }
        Native::ObjectPreventExtensions => {
            let subject = arg(args, 0);
            if let Some(object) = subject.as_object() {
                if !vm.prevent_extensions_object(object)? {
                    return Err(
                        vm.throw_error(ErrorKind::Type, "proxy preventExtensions returned false")
                    );
                }
            }
            Ok(subject)
        }
        Native::ObjectIsExtensible => Ok(Value::bool(match arg(args, 0).as_object() {
            Some(object) => vm.is_extensible_object(object)?,
            None => false,
        })),
        Native::ObjectFreeze | Native::ObjectSeal => {
            let subject = arg(args, 0);
            if let Some(object) = subject.as_object() {
                set_integrity_level(vm, object, native == Native::ObjectFreeze)?;
            }
            Ok(subject)
        }
        Native::ObjectIsFrozen | Native::ObjectIsSealed => match arg(args, 0).as_object() {
            Some(object) => {
                let frozen = native == Native::ObjectIsFrozen;
                Ok(Value::bool(test_integrity_level(vm, object, frozen)?))
            }
            None => Ok(Value::bool(true)),
        },
        Native::ReflectPreventExtensions => {
            let target = reflect_object(vm, arg(args, 0))?;
            Ok(Value::bool(vm.prevent_extensions_object(target)?))
        }
        Native::ReflectIsExtensible => {
            let target = reflect_object(vm, arg(args, 0))?;
            Ok(Value::bool(vm.is_extensible_object(target)?))
        }
        Native::SymbolCtor => {
            if construct {
                return Err(vm.throw_error(ErrorKind::Type, "Symbol is not a constructor"));
            }
            let description = arg(args, 0);
            let text = if description.is_undefined() {
                None
            } else {
                Some(vm.coerce_js_string(description)?)
            };
            let atom = vm.heap.new_symbol(text)?;
            Ok(Value::symbol(atom.0))
        }
        Native::SymbolFor => {
            let key = vm.coerce_js_string(arg(args, 0))?;
            if let Some(existing) = vm.heap.atoms.registered_symbol(&key) {
                return Ok(Value::symbol(existing.0));
            }
            let atom = vm
                .heap
                .new_symbol(Some(key.try_clone().ok_or(Exn::OUT_OF_MEMORY)?))?;
            let available = vm.heap.available_bytes();
            vm.heap.atoms.register_symbol(key, atom, available)?;
            Ok(Value::symbol(atom.0))
        }
        Native::SymbolKeyFor => {
            let Some(symbol) = arg(args, 0).as_symbol() else {
                return Err(vm.throw_error(ErrorKind::Type, "Symbol.keyFor requires a symbol"));
            };
            let Some(key) = vm.heap.atoms.description(Atom(symbol)) else {
                return Ok(Value::UNDEFINED);
            };
            let key = key.try_clone().ok_or(Exn::OUT_OF_MEMORY)?;
            if vm.heap.atoms.registered_symbol(&key) == Some(Atom(symbol)) {
                vm.alloc_string_value(key)
            } else {
                Ok(Value::UNDEFINED)
            }
        }
        Native::SymbolToString => {
            let symbol = this_symbol(vm, this)?;
            symbol_descriptive_string(vm, symbol)
        }
        Native::SymbolValueOf | Native::SymbolToPrimitive => {
            Ok(Value::symbol(this_symbol(vm, this)?))
        }
        Native::SymbolDescription => {
            let symbol = this_symbol(vm, this)?;
            match vm.heap.atoms.description(Atom(symbol)) {
                Some(text) => {
                    let text = text.try_clone().ok_or(Exn::OUT_OF_MEMORY)?;
                    vm.alloc_string_value(text)
                }
                None => Ok(Value::UNDEFINED),
            }
        }
        Native::ReflectSet => {
            let target = reflect_object(vm, arg(args, 0))?;
            let key = vm.property_key(arg(args, 1), true)?;
            let receiver = if args.len() > 3 {
                arg(args, 3)
            } else {
                Value::object(target)
            };
            Ok(Value::bool(vm.set_with_receiver(
                target,
                key,
                arg(args, 2),
                receiver,
            )?))
        }
        Native::ReflectSetPrototypeOf => {
            let target = reflect_object(vm, arg(args, 0))?;
            let proto = arg(args, 1);
            if !proto.is_null() && proto.as_object().is_none() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Object prototype may only be an Object or null",
                ));
            }
            let stored = crate::proxy::set_prototype_of_object(vm, target, proto)?;
            Ok(Value::bool(stored))
        }
        Native::ArrayFill => {
            let this = array_receiver(vm, this)?;
            let length = array_index_length(vm, this)?;
            let start = relative_index(number_arg(vm, args, 1)?, length as usize);
            let end = if arg(args, 2) == Value::UNDEFINED {
                length as usize
            } else {
                relative_index(number_arg(vm, args, 2)?, length as usize)
            };
            let value = arg(args, 0);
            let mut work = Work::new();
            if vm.try_fill_elements(this, start, end, value)? {
                return Ok(this);
            }
            for index in start..end {
                work.add(vm, 1)?;
                vm.set_keyed_throwing(this, Value::number(index as f64), value)?;
            }
            work.finish(vm)?;
            Ok(this)
        }
        Native::ArrayOf => {
            let length = args.len() as u64;
            // The result is constructed from `this` with the count, as Array.of specifies.
            let target = create_result(vm, this, &[Value::number(length as f64)])?;
            for (index, &value) in args.iter().enumerate() {
                create_data_index(vm, target, index as u64, value)?;
            }
            set_length(vm, target, length)?;
            Ok(target)
        }
        Native::ObjectIsPrototypeOf => {
            let Some(mut current) = arg(args, 0).as_object() else {
                return Ok(Value::FALSE);
            };
            if this.is_nullish() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Object.prototype.isPrototypeOf called on null or undefined",
                ));
            }
            // A primitive receiver is boxed into a fresh object, which no chain contains.
            let Some(target) = this.as_object() else {
                return Ok(Value::FALSE);
            };
            let mut work = Work::new();
            loop {
                work.add(vm, 1)?;
                match vm.prototype_of_object(current)?.as_object() {
                    Some(proto) if proto == target => {
                        work.finish(vm)?;
                        return Ok(Value::TRUE);
                    }
                    Some(proto) => current = proto,
                    None => {
                        work.finish(vm)?;
                        return Ok(Value::FALSE);
                    }
                }
            }
        }
        Native::ObjectToLocaleString => {
            if this.is_nullish() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Object.prototype.toLocaleString called on null or undefined",
                ));
            }
            let to_string = vm.get_named_uncached(this, names::TO_STRING)?;
            if !vm.is_callable(to_string) {
                return Err(vm.throw_error(ErrorKind::Type, "toString is not a function"));
            }
            vm.call_value(to_string, this, &[])
        }
        Native::ObjectKeys => own_keys_array(vm, arg(args, 0), true),
        Native::ObjectGetOwnPropertyNames => own_keys_array(vm, arg(args, 0), false),
        Native::ObjectGetOwnPropertyDescriptor => {
            let subject = arg(args, 0);
            if subject.is_nullish() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Cannot convert undefined or null to object",
                ));
            }
            let object = array_receiver(vm, subject)?;
            let name = vm.coerce_property_key(arg(args, 1))?;
            let key = match object.as_object() {
                Some(target) => vm.lookup_key(name, target)?,
                None => vm.property_key(name, false)?,
            };
            let found = match object.as_object() {
                Some(target) => own_descriptor(vm, target, key)?,
                None => None,
            };
            match found {
                Some(desc) => descriptor_object(vm, desc),
                None => Ok(Value::UNDEFINED),
            }
        }
        Native::ObjectDefineProperty => {
            let Some(target) = arg(args, 0).as_object() else {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Object.defineProperty called on non-object",
                ));
            };
            let key = vm.property_key(arg(args, 1), true)?;
            let attributes = arg(args, 2);
            if attributes.as_object().is_none() {
                return Err(
                    vm.throw_error(ErrorKind::Type, "Property description must be an object")
                );
            }
            let desc = to_property_descriptor(vm, attributes)?;
            if !vm.define_property(target, key, desc)? {
                return Err(vm.throw_error(ErrorKind::Type, "Cannot redefine property"));
            }
            Ok(Value::object(target))
        }
        Native::ObjectPropertyIsEnumerable => {
            let name = vm.coerce_property_key(arg(args, 0))?;
            if this.is_nullish() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Object.prototype.propertyIsEnumerable called on null or undefined",
                ));
            }
            let key = match this.as_object() {
                Some(target) => vm.lookup_key(name, target)?,
                None => vm.property_key(name, false)?,
            };
            Ok(Value::bool(match (this.as_object(), key) {
                (Some(target), _) => own_descriptor(vm, target, key)?
                    .is_some_and(|desc| desc.enumerable == Some(true)),
                // A primitive string's wrapper has its characters as enumerable properties.
                (None, Key::Index(index)) => match this.as_string() {
                    Some(string) => (index as usize) < vm.heap.string_len(string)?,
                    None => false,
                },
                (None, _) => false,
            }))
        }
        Native::ObjectCreate => {
            let proto = arg(args, 0);
            if !proto.is_null() && proto.as_object().is_none() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Object prototype may only be an Object or null",
                ));
            }
            let object = vm.heap.alloc_object(proto, Kind::Ordinary)?;
            let props = arg(args, 1);
            if !props.is_undefined() {
                define_properties(vm, object, props)?;
            }
            Ok(Value::object(object))
        }
        Native::ObjectGetPrototypeOf => {
            let subject = arg(args, 0);
            if subject.is_nullish() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Cannot convert undefined or null to object",
                ));
            }
            match subject.as_object() {
                Some(object) => vm.prototype_of_object(object),
                None => Ok(Value::object(vm.primitive_proto(subject, None)?)),
            }
        }
        Native::ObjectSetPrototypeOf => {
            let target = arg(args, 0);
            if target.is_nullish() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Object.setPrototypeOf called on null or undefined",
                ));
            }
            let proto = arg(args, 1);
            if !proto.is_null() && proto.as_object().is_none() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Object prototype may only be an Object or null",
                ));
            }
            if let Some(object) = target.as_object() {
                if vm.is_proxy(object) {
                    if !crate::proxy::set_prototype(vm, object, proto)? {
                        return Err(
                            vm.throw_error(ErrorKind::Type, "proxy setPrototypeOf returned false")
                        );
                    }
                    return Ok(target);
                }
                // Object.prototype is an immutable prototype exotic object.
                if object == vm.realm.object_proto && vm.heap.object(object)?.proto() != proto {
                    return Err(vm.throw_error(
                        ErrorKind::Type,
                        "Immutable prototype object cannot change its prototype",
                    ));
                }
                // A non-extensible object keeps its prototype, so a change is refused.
                if vm.heap.object(object)?.non_extensible()
                    && vm.heap.object(object)?.proto() != proto
                {
                    return Err(vm.throw_error(ErrorKind::Type, "Object is not extensible"));
                }
                // A chain that would contain `object` again is cyclic and is refused.
                let mut current = proto.as_object();
                while let Some(handle) = current {
                    if handle == object {
                        return Err(vm.throw_error(ErrorKind::Type, "Cyclic prototype value"));
                    }
                    current = vm.heap.object(handle)?.proto().as_object();
                }
                vm.heap.object_mut(object)?.set_proto(proto);
            }
            Ok(target)
        }
        Native::ObjectDefineProperties => {
            let Some(target) = arg(args, 0).as_object() else {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Object.defineProperties called on non-object",
                ));
            };
            define_properties(vm, target, arg(args, 1))?;
            Ok(Value::object(target))
        }
        Native::ObjectGetOwnPropertyDescriptors => {
            let subject = arg(args, 0);
            if subject.is_nullish() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Cannot convert undefined or null to object",
                ));
            }
            let source = to_object_value(vm, subject)?;
            let source_object = source
                .as_object()
                .ok_or(Exn(&Failure::Internal("descriptor source")))?;
            let proto = Value::object(vm.realm.object_proto);
            let result = vm.heap.alloc_object(proto, Kind::Ordinary)?;
            for key in vm.own_keys(source_object)? {
                vm.tick()?;
                let Some(desc) = own_descriptor(vm, source_object, key)? else {
                    continue;
                };
                let descriptor = descriptor_object(vm, desc)?;
                let name = key_atom(vm, key)?;
                vm.heap.add_property(result, name, descriptor)?;
            }
            Ok(Value::object(result))
        }
        Native::ObjectValues => enumerable_pairs(vm, arg(args, 0), false),
        Native::ObjectEntries => enumerable_pairs(vm, arg(args, 0), true),
        Native::ObjectAssign => {
            let target = to_object_value(vm, arg(args, 0))?;
            let mut roots = args.to_vec();
            roots.resize(args.len().max(1) + 1, Value::UNDEFINED);
            roots[0] = target;
            vm.with_roots_and_names(&roots, |vm, at| {
                let source = at + roots.len() - 1;
                for from in at + 1..source {
                    if vm.native_roots[from].is_nullish() {
                        continue;
                    }
                    let object = to_object_value(vm, vm.native_roots[from])?;
                    vm.native_roots[source] = object;
                    let object = object
                        .as_object()
                        .ok_or(Exn(&Failure::Internal("assign source")))?;
                    // The string keys come before the symbols, and each key's enumerability is
                    // read when its turn comes.
                    let keys = vm.own_keys(object)?;
                    vm.root_keys(&keys)?;
                    for key in keys {
                        vm.tick()?;
                        let value = vm.native_roots[source];
                        let object = value
                            .as_object()
                            .ok_or(Exn(&Failure::Internal("assign source")))?;
                        let enumerable = own_descriptor(vm, object, key)?
                            .is_some_and(|desc| desc.enumerable == Some(true));
                        if !enumerable {
                            continue;
                        }
                        let value = get_own_key_value(vm, value, key)?;
                        // Object.assign uses a throwing [[Set]], so a refused property is a
                        // TypeError.
                        let name = key_value(vm, key)?;
                        vm.set_keyed_throwing(vm.native_roots[at], name, value)?;
                        vm.collect_between();
                    }
                    vm.native_roots.truncate(source + 1);
                }
                Ok(vm.native_roots[at])
            })
        }
        Native::FunctionCtor => dynamic_function_of(vm, args, "function"),
        Native::GeneratorFunctionCtor => dynamic_function_of(vm, args, "function*"),
        Native::AsyncFunctionCtor => dynamic_function_of(vm, args, "async function"),
        Native::AsyncGeneratorFunctionCtor => dynamic_function_of(vm, args, "async function*"),
        Native::FunctionBind => {
            let Some(target) = this.as_object() else {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Function.prototype.bind called on non-function",
                ));
            };
            if !vm.is_callable(this) {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Function.prototype.bind called on non-function",
                ));
            }
            // BoundFunctionCreate uses the target's observable [[GetPrototypeOf]].
            // A callable Proxy stores its target separately; reading its
            // private heap proto would skip the proxy trap (often yielding null).
            let proto = vm.prototype_of_object(target)?;
            let data = new_array(vm)?;
            store_element(vm, data, 0, this)?;
            store_element(vm, data, 1, arg(args, 0))?;
            for (offset, &value) in args.iter().skip(1).enumerate() {
                let index = u32::try_from(offset + 2)
                    .map_err(|_| vm.throw_error(ErrorKind::Range, "Invalid array length"))?;
                store_element(vm, data, index, value)?;
            }
            let bound = vm.heap.alloc_object(proto, Kind::Bound { data: data.0 })?;
            let length = bound_length(vm, this, args.len().saturating_sub(1))?;
            vm.heap
                .add_property_with(bound, names::LENGTH, length, ATTR_CONFIGURABLE)?;
            let name = bound_name(vm, this)?;
            vm.heap
                .add_property_with(bound, names::NAME, name, ATTR_CONFIGURABLE)?;
            Ok(Value::object(bound))
        }
    }
}

/// EvaluateImportCall after its arguments are evaluated (ECMA-262 13.3.10.1 steps 5-12): the
/// specifier is converted to a string and the import attributes are read, and an error rejects
/// the promise. Otherwise the module is loaded, linked and evaluated (ContinueDynamicImport).
pub(crate) fn import_call(
    vm: &mut Vm,
    specifier: Value,
    options: Value,
    referrer: Option<u32>,
    phase: u8,
) -> VmResult<Value> {
    let promise = vm.new_promise(vm.realm.promise_proto)?;
    vm.native_roots.push(Value::object(promise));
    let outcome = import_call_checks(vm, specifier, options);
    let result = match outcome {
        Ok((specifier, attributes)) => {
            let specifier = specifier.to_rust_string();
            vm.dynamic_import(promise, referrer, &specifier, &attributes, phase)
        }
        Err(error) => vm
            .thrown_value(error)
            .and_then(|reason| vm.settle_promise(promise, crate::promise::REJECTED, reason)),
    };
    vm.native_roots.pop();
    result?;
    Ok(Value::object(promise))
}

type Attributes = Vec<(std::rc::Rc<str>, std::rc::Rc<str>)>;

fn import_call_checks(
    vm: &mut Vm,
    specifier: Value,
    options: Value,
) -> VmResult<(JsStr, Attributes)> {
    let specifier = vm.coerce_js_string(specifier)?;
    let mut list = Vec::new();
    if options.is_undefined() {
        return Ok((specifier, list));
    }
    if options.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "import options must be an object"));
    }
    let with = vm.heap.intern_str("with").map_err(Exn::from)?;
    let attributes = vm.get_named_uncached(options, with)?;
    if attributes.is_undefined() {
        return Ok((specifier, list));
    }
    let Some(object) = attributes.as_object() else {
        return Err(vm.throw_error(ErrorKind::Type, "import attributes must be an object"));
    };
    for key in vm.own_keys(object)? {
        vm.tick()?;
        if is_symbol_key(vm, key) {
            continue;
        }
        let enumerable =
            own_descriptor(vm, object, key)?.is_some_and(|desc| desc.enumerable == Some(true));
        if !enumerable {
            continue;
        }
        let value = get_own_key_value(vm, attributes, key)?;
        let Some(text) = value.as_string() else {
            return Err(vm.throw_error(ErrorKind::Type, "an import attribute must be a string"));
        };
        let text = vm.heap.flat(text).map_err(Exn::from)?.to_rust_string();
        let name = key_text(vm, key)?;
        list.push((std::rc::Rc::from(name), std::rc::Rc::from(text)));
    }
    Ok((specifier, list))
}

/// The text of a string property key.
fn key_text(vm: &mut Vm, key: Key) -> VmResult<String> {
    Ok(match key {
        Key::Index(index) => index.to_string(),
        Key::Atom(atom) => vm
            .heap
            .atoms
            .name(atom)
            .map(JsStr::to_rust_string)
            .unwrap_or_default(),
        Key::Absent => String::new(),
    })
}

#[cfg(test)]
mod bootstrap_atom_cache_tests {
    use super::*;

    #[test]
    fn cache_resolves_collisions_and_preserves_non_ascii_names() {
        let mut heap = Heap::new(1024 * 1024);
        let function_proto = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("prototype");
        let mut builder = Builder {
            heap: &mut heap,
            function_proto,
            realm: 0,
            native_shape: None,
            frequent_names: [Value::UNDEFINED; 16],
            property_atoms: [u32::MAX; BOOTSTRAP_ATOM_CACHE_SLOTS],
        };
        // Same length, first byte and last byte: both names occupy the
        // same cache slot, so complete-name validation is essential.
        let car = builder.intern_property_name("car").expect("car atom");
        let cur = builder.intern_property_name("cur").expect("cur atom");
        assert_ne!(car, cur);
        assert_eq!(builder.intern_property_name("car"), Ok(car));
        assert_eq!(builder.intern_property_name("cur"), Ok(cur));
        let accented = builder.intern_property_name("café").expect("unicode atom");
        assert_eq!(builder.intern_property_name("café"), Ok(accented));
        assert_ne!(accented, car);
    }
}

#[cfg(test)]
mod number_text_tests {
    use super::{NumberText, fixed_text, significant_digits as fast_digits};

    // The definitions, from the exact decimal of every number.
    fn fixed_string(magnitude: f64, digits: usize) -> String {
        // Every finite f64 has at most 1074 fractional digits, so this expansion is exact.
        let exact = format!("{magnitude:.1074}");
        let (whole, fraction) = exact.split_once('.').unwrap_or((exact.as_str(), ""));
        let mut units: Vec<u8> = whole.bytes().chain(fraction.bytes().take(digits)).collect();
        if fraction
            .as_bytes()
            .get(digits)
            .is_some_and(|&next| next >= b'5')
        {
            let mut carry = true;
            for unit in units.iter_mut().rev() {
                if *unit == b'9' {
                    *unit = b'0';
                } else {
                    *unit += 1;
                    carry = false;
                    break;
                }
            }
            if carry {
                units.insert(0, b'1');
            }
        }
        let mut text: String = units.iter().map(|&unit| char::from(unit)).collect();
        if digits > 0 {
            text.insert(text.len() - digits, '.');
        }
        text
    }

    fn significant_digits(magnitude: f64, count: usize) -> (Vec<u8>, i32) {
        if magnitude == 0.0 {
            return (vec![b'0'; count], 0);
        }
        // Every finite f64 has at most 1074 fractional digits, so this expansion is exact.
        let exact = format!("{magnitude:.1074}");
        let (whole, fraction) = exact.split_once('.').unwrap_or((exact.as_str(), ""));
        let all: Vec<u8> = whole.bytes().chain(fraction.bytes()).collect();
        let first = all.iter().position(|&digit| digit != b'0').unwrap_or(0);
        let mut exponent = whole.len() as i32 - 1 - first as i32;
        let mut digits: Vec<u8> = all[first..].iter().take(count).copied().collect();
        digits.resize(count, b'0');
        if all.get(first + count).is_some_and(|&next| next >= b'5') {
            let mut carry = true;
            for digit in digits.iter_mut().rev() {
                if *digit == b'9' {
                    *digit = b'0';
                } else {
                    *digit += 1;
                    carry = false;
                    break;
                }
            }
            if carry {
                digits.insert(0, b'1');
                digits.pop();
                exponent += 1;
            }
        }
        (digits, exponent)
    }

    fn check(value: f64, digits: usize) {
        if value < 1e21 {
            assert_eq!(
                fixed_text(value, digits).as_bytes(),
                fixed_string(value, digits).as_bytes(),
                "{value:e} with {digits} places"
            );
        }
        assert_eq!(
            fast_digits(value, digits + 1),
            significant_digits(value, digits + 1),
            "{digits} and one digits of {value:e}"
        );
    }

    #[test]
    fn rounding_agrees_with_the_exact_decimal() {
        let ties = [
            0.5,
            1.5,
            2.5,
            9.5,
            99.5,
            0.25,
            0.75,
            1.25,
            9.75,
            0.125,
            0.375,
            1.005,
            0.0625,
            8.345,
            9.999_999,
            5e-324,
            25.0,
            35.0,
            250.0,
            950.0,
            995.0,
            9995.0,
            1.45e20,
            2.5e22,
            f64::MAX,
            f64::MIN_POSITIVE,
            1e21,
            123.456,
            0.000_001,
            1e-7,
            5e20,
            4_503_599_627_370_497.5,
        ];
        for value in ties {
            for digits in (0..12).chain([15, 16, 17, 20, 21, 52, 99]) {
                check(value, digits);
            }
        }
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        for round in 0..4000 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let digits = (state % 9) as usize;
            let any = f64::from_bits(state >> 1);
            if any.is_finite() {
                check(any, digits);
            }
            // Few binary places, which are often ties.
            check(
                (state >> 44) as f64 / f64::from(1u32 << (round % 12)),
                digits,
            );
            // And integers with zeros at the end.
            check((state >> 50) as f64 * 5.0 * 10f64.powi(round % 5), digits);
        }
    }

    #[test]
    fn the_longest_text_has_room() {
        let text = fixed_text(-999_999_999_999_999_900_000.0, 100);
        assert_eq!(text.as_bytes().len(), 123);
        assert_eq!(
            NumberText::of(-1.797_693_134_862_315_7e308)
                .as_bytes()
                .len(),
            24
        );
    }
}

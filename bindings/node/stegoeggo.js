'use strict'

/**
 * Public Node entry point for the StegoEggo napi-rs binding.
 *
 * Wraps the generated native operations in Promises with structured errors.
 */

const native = require('./index.js')

/** Every structured field a binding failure can carry, in stable order. */
const STRUCTURED_FIELDS = [
  'resource',
  'required',
  'available',
  'size',
  'limit',
  'width',
  'height',
  'maxWidth',
  'maxHeight',
  'kind',
  'count',
]

// napi-rs raises raw Node-API statuses before binding codes exist; map those
// onto the stable `ERR_STEGOEGGO_*` family.
function normalizeNativeCode (code) {
  if (typeof code === 'string' && code.startsWith('ERR_STEGOEGGO_')) {
    return code
  }
  if (code === 'InvalidArg' || code === 'ERR_INVALID_ARG_TYPE') {
    return 'ERR_STEGOEGGO_INVALID_CONFIG'
  }
  return 'ERR_STEGOEGGO_INTERNAL'
}

/** Builds the public `Error` from a native failure DTO. */
function toPublicError (dto) {
  const error = new Error(
    typeof dto?.message === 'string' ? dto.message : 'stegoeggo operation failed'
  )
  error.name = 'StegoEggoError'
  error.code = normalizeNativeCode(dto?.code)
  for (const field of STRUCTURED_FIELDS) {
    if (dto && dto[field] !== null && dto[field] !== undefined) {
      error[field] = dto[field]
    }
  }
  return error
}

function unwrap (outcome) {
  if (outcome && outcome.error) {
    throw toPublicError(outcome.error)
  }
  return outcome
}

// Native throws still become structured rejections so callers only see the
// Promise contract.
async function settle (operation) {
  let outcome
  try {
    outcome = await operation()
  } catch (nativeError) {
    throw toPublicError({
      code: nativeError?.code,
      message: nativeError?.message ?? String(nativeError),
    })
  }
  return unwrap(outcome)
}

/**
 * Protects encoded PNG/JPEG/WebP bytes; runs on a libuv worker thread and
 * rejects with a structured `StegoEggoError`.
 */
async function protect (data, request) {
  const outcome = await settle(() => native.protectInternal(data, request))
  return outcome.data
}

/** Protects encoded bytes and returns the degradation warnings. */
async function protectWithWarnings (data, request) {
  const outcome = await settle(() => native.protectWithWarningsInternal(data, request))
  return { data: outcome.data, warnings: outcome.warnings }
}

/** Protects encoded bytes and returns the execution report. */
async function protectWithReport (data, request) {
  const outcome = await settle(() => native.protectWithReportInternal(data, request))
  return { data: outcome.data, report: outcome.report }
}

/**
 * Verifies encoded bytes and returns the canonical report; never rejects for a
 * missing or invalid marker.
 */
async function verify (data, options) {
  const outcome = await settle(() =>
    native.verifyInternal(data, options?.macKey, options?.resourceLimits)
  )
  return outcome.report
}

module.exports = {
  ...native,
  protect,
  protectWithWarnings,
  protectWithReport,
  verify,
  toPublicError,
}

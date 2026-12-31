use crate::resource_limits::ResourceLimits;
use crate::types::{
    classify_plus_data_mining_value, DmiValue, EvidenceChannel, ParsedDmiRepresentation,
    RightsSignalKind,
};
use crate::xmp::extract_xmp_properties;

#[derive(Debug, Default)]
pub(crate) struct NoticeFields {
    pub(crate) copyright_holder: Option<String>,
    pub(crate) creator: Option<String>,
    pub(crate) contact: Option<String>,
    pub(crate) rights_url: Option<String>,
    pub(crate) usage_terms: Option<String>,
    pub(crate) ai_constraints: Option<String>,
    pub(crate) license_url: Option<String>,
    pub(crate) web_statement_of_rights: Option<String>,
    pub(crate) credit_line: Option<String>,
    pub(crate) copyright_owner: Option<String>,
    pub(crate) licensor_name: Option<String>,
    pub(crate) licensor_email: Option<String>,
    pub(crate) licensor_url: Option<String>,
    pub(crate) metadata_date: Option<String>,
    pub(crate) notice_applied_at: Option<String>,
}

#[derive(Clone, Copy)]
pub(crate) enum Format {
    Png,
    Jpeg,
    WebP,
}

pub(crate) fn detect_format(bytes: &[u8]) -> Option<Format> {
    if bytes.len() >= 8 && bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(Format::Png)
    } else if bytes.len() >= 2 && bytes.starts_with(&[0xFF, 0xD8]) {
        Some(Format::Jpeg)
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(Format::WebP)
    } else {
        None
    }
}

pub(crate) fn extract_png_notice(
    png_data: &[u8],
    channels: &mut Vec<EvidenceChannel>,
    seed: &mut Option<u64>,
) -> NoticeFields {
    let mut copyright_holder: Option<String> = None;
    let mut creator: Option<String> = None;
    let mut contact: Option<String> = None;
    let mut rights_url: Option<String> = None;
    let mut usage_terms: Option<String> = None;
    let mut ai_constraints: Option<String> = None;
    let mut license_url: Option<String> = None;
    let mut web_statement_of_rights: Option<String> = None;
    let mut credit_line: Option<String> = None;
    let mut copyright_owner: Option<String> = None;
    let mut licensor_name: Option<String> = None;
    let mut licensor_email: Option<String> = None;
    let mut licensor_url: Option<String> = None;
    let mut metadata_date: Option<String> = None;
    let mut notice_applied_at: Option<String> = None;
    let mut found_text = false;
    let mut found_xmp = false;

    let mut pos = 8;
    while pos + 12 <= png_data.len() {
        let chunk_len = u32::from_be_bytes([
            png_data[pos],
            png_data[pos + 1],
            png_data[pos + 2],
            png_data[pos + 3],
        ]) as usize;
        let chunk_type = &png_data[pos + 4..pos + 8];

        if chunk_type == b"IEND" {
            break;
        }

        if chunk_type == b"tEXt" || chunk_type == b"iTXt" {
            let Some(data_start) = pos.checked_add(8) else {
                break;
            };
            let Some(raw_end) = data_start.checked_add(chunk_len) else {
                break;
            };
            if raw_end > png_data.len() {
                break;
            }
            let data_end = raw_end;
            if data_start > data_end {
                break;
            }
            let data = &png_data[data_start..data_end];

            if let Some(null_pos) = data.iter().position(|&b| b == 0) {
                let key = &data[..null_pos];
                let key = key.strip_prefix(b"StegoEggo:").unwrap_or(key);
                let value_raw = &data[null_pos + 1..];
                let value_str = if let Some(end) = value_raw.iter().position(|&b| b == 0) {
                    String::from_utf8_lossy(&value_raw[..end]).into_owned()
                } else {
                    String::from_utf8_lossy(value_raw).into_owned()
                };

                if key == b"X-Protection-Seed" && seed.is_none() {
                    let seed_bytes = value_raw.split(|&b| b == 0).next().unwrap_or_default();
                    if let Ok(seed_text) = std::str::from_utf8(seed_bytes) {
                        if let Ok(s) = seed_text.parse() {
                            *seed = Some(s);
                        }
                    }
                }

                match key {
                    b"Copyright" => {
                        let holder = value_str
                            .strip_prefix("Copyright (c) ")
                            .unwrap_or(&value_str);
                        copyright_holder = Some(holder.to_string());
                        found_text = true;
                    }
                    b"Contact" => {
                        contact = Some(value_str);
                        found_text = true;
                    }
                    b"License" => {
                        rights_url = Some(value_str.clone());
                        license_url = Some(value_str);
                        found_text = true;
                    }
                    b"UsageTerms" => {
                        usage_terms = Some(value_str);
                        found_text = true;
                    }
                    b"AIConstraints" => {
                        ai_constraints = Some(value_str);
                        found_text = true;
                    }
                    b"WebStatementOfRights" => {
                        rights_url = Some(value_str.clone());
                        web_statement_of_rights = Some(value_str);
                        found_text = true;
                    }
                    b"Creator" => {
                        creator = Some(value_str);
                        found_text = true;
                    }
                    b"CreditLine" => {
                        credit_line = Some(value_str);
                        found_text = true;
                    }
                    b"CopyrightOwner" => {
                        copyright_owner = Some(value_str);
                        found_text = true;
                    }
                    b"LicensorName" => {
                        licensor_name = Some(value_str);
                        found_text = true;
                    }
                    b"LicensorEmail" => {
                        licensor_email = Some(value_str);
                        found_text = true;
                    }
                    b"LicensorURL" => {
                        licensor_url = Some(value_str);
                        found_text = true;
                    }
                    b"MetadataDate" => {
                        metadata_date = Some(value_str);
                        found_text = true;
                    }
                    b"NoticeAppliedAt" => {
                        notice_applied_at = Some(value_str);
                        found_text = true;
                    }
                    b"DMI-PROHIBITED" => {
                        found_text = true;
                    }
                    _ => {}
                }
            }

            if chunk_type == b"iTXt" {
                let Some(inner_start) = pos.checked_add(8) else {
                    break;
                };
                let Some(inner_raw) = inner_start.checked_add(chunk_len) else {
                    break;
                };
                let inner_end = inner_raw.min(png_data.len());
                if inner_start <= inner_end {
                    let prefix_len = b"XML:com.adobe.xmp".len().min(inner_end - inner_start);
                    let Some(prefix_end) = inner_start.checked_add(prefix_len) else {
                        break;
                    };
                    if prefix_end <= inner_end
                        && prefix_len == b"XML:com.adobe.xmp".len()
                        && &png_data[inner_start..prefix_end] == b"XML:com.adobe.xmp"
                        && png_data.get(prefix_end) == Some(&0)
                        && png_data.get(prefix_end + 1).is_some_and(|flag| *flag <= 1)
                        && png_data.get(prefix_end + 2) == Some(&0)
                        && !found_xmp
                    {
                        found_xmp = true;
                        if !found_text {
                            channels.push(EvidenceChannel::PngXmp);
                        }
                    }
                }
            }
        }

        let Some(next_pos) = pos.checked_add(12).and_then(|p| p.checked_add(chunk_len)) else {
            break;
        };
        pos = next_pos;
    }

    if found_text {
        channels.push(EvidenceChannel::PngText);
    }
    if found_xmp && !channels.contains(&EvidenceChannel::PngXmp) {
        channels.push(EvidenceChannel::PngXmp);
    }

    NoticeFields {
        copyright_holder,
        creator,
        contact,
        rights_url,
        usage_terms,
        ai_constraints,
        license_url,
        web_statement_of_rights,
        credit_line,
        copyright_owner,
        licensor_name,
        licensor_email,
        licensor_url,
        metadata_date,
        notice_applied_at,
    }
}

pub(crate) fn extract_xmp_dmi_from_png_with_limits(
    png_data: &[u8],
    dmi: &mut Option<DmiValue>,
    tdm_reserved: &mut Option<bool>,
    canonical_dmi: &mut Option<DmiValue>,
    legacy_dmi: &mut Option<DmiValue>,
    rights_signal_kind: &mut Option<RightsSignalKind>,
    limits: &ResourceLimits,
) {
    let mut pos = 8;
    while pos + 12 <= png_data.len() {
        let chunk_len = u32::from_be_bytes([
            png_data[pos],
            png_data[pos + 1],
            png_data[pos + 2],
            png_data[pos + 3],
        ]) as usize;
        let chunk_type = &png_data[pos + 4..pos + 8];

        if chunk_type == b"IEND" {
            break;
        }

        if chunk_type == b"iTXt" {
            let Some(data_start) = pos.checked_add(8) else {
                break;
            };
            let Some(raw_end) = data_start.checked_add(chunk_len) else {
                break;
            };
            if raw_end > png_data.len() {
                break;
            }
            let data_end = raw_end;
            if data_start > data_end {
                break;
            }
            let data = &png_data[data_start..data_end];

            if chunk_len > limits.max_xmp_bytes() {
                let Some(next_pos) = pos.checked_add(12).and_then(|p| p.checked_add(chunk_len))
                else {
                    break;
                };
                pos = next_pos;
                continue;
            }

            if let Some(null_pos) = data.iter().position(|&b| b == 0) {
                let key = &data[..null_pos];
                if key == b"XML:com.adobe.xmp" {
                    let value_raw = &data[null_pos + 1..];
                    if value_raw.len() >= 3 {
                        let value = &value_raw[3..];
                        if let Ok(xmp_str) = std::str::from_utf8(value) {
                            parse_xmp_for_dmi_with_limits(
                                xmp_str,
                                dmi,
                                tdm_reserved,
                                canonical_dmi,
                                legacy_dmi,
                                rights_signal_kind,
                                limits,
                            );
                        }
                    }
                }
            }
        }

        let Some(next_pos) = pos.checked_add(12).and_then(|p| p.checked_add(chunk_len)) else {
            break;
        };
        pos = next_pos;
    }
}

pub(crate) fn extract_jpeg_notice(
    jpeg_data: &[u8],
    channels: &mut Vec<EvidenceChannel>,
    seed: &mut Option<u64>,
) -> NoticeFields {
    let mut copyright_holder: Option<String> = None;
    let mut creator: Option<String> = None;
    let mut contact: Option<String> = None;
    let mut rights_url: Option<String> = None;
    let mut usage_terms: Option<String> = None;
    let mut ai_constraints: Option<String> = None;
    let mut license_url: Option<String> = None;
    let mut web_statement_of_rights: Option<String> = None;
    let mut credit_line: Option<String> = None;
    let mut copyright_owner: Option<String> = None;
    let mut licensor_name: Option<String> = None;
    let mut licensor_email: Option<String> = None;
    let mut licensor_url: Option<String> = None;
    let mut metadata_date: Option<String> = None;
    let mut notice_applied_at: Option<String> = None;
    let mut found_comment = false;
    let mut found_iptc = false;
    let mut found_xmp = false;

    let mut pos = 2;
    while pos + 2 <= jpeg_data.len() {
        if jpeg_data[pos] != 0xFF {
            pos += 1;
            continue;
        }

        let marker = jpeg_data[pos + 1];

        if marker == 0xD9 || marker == 0xDA {
            break;
        }

        if marker == 0x00 {
            pos += 1;
            continue;
        }

        if marker == 0xFE {
            if pos + 4 > jpeg_data.len() {
                break;
            }
            let comment_len = u16::from_be_bytes([jpeg_data[pos + 2], jpeg_data[pos + 3]]) as usize;
            if comment_len < 2 {
                let Some(next) = pos.checked_add(2).and_then(|p| p.checked_add(comment_len)) else {
                    break;
                };
                pos = next;
                continue;
            }
            let Some(comment_start) = pos.checked_add(4) else {
                break;
            };
            let Some(raw_end) = comment_start.checked_add(comment_len.saturating_sub(2)) else {
                break;
            };
            if raw_end > jpeg_data.len() {
                break;
            }
            let comment_end = raw_end;
            if comment_start > comment_end {
                break;
            }
            let comment = &jpeg_data[comment_start..comment_end];

            if comment.starts_with(b"cloakrs:v1:") {
                if let Some((s, _level, _intensity)) =
                    crate::protected::metadata_trap::RightsMetadataProtector::parse_structured_com_payload(comment)
                {
                    if seed.is_none() {
                        *seed = Some(s);
                    }
                }
            }

            if let Ok(comment_str) = String::from_utf8(comment.to_vec()) {
                if let Some(s) = comment_str.strip_prefix("X-Protection-Seed: ") {
                    if seed.is_none() {
                        *seed = s.trim().parse().ok();
                    }
                }

                match parse_com_kv(&comment_str) {
                    Some(ComField::Copyright(v)) => {
                        copyright_holder = Some(v);
                        found_comment = true;
                    }
                    Some(ComField::Contact(v)) => {
                        contact = Some(v);
                        found_comment = true;
                    }
                    Some(ComField::License(v)) => {
                        rights_url = Some(v.clone());
                        license_url = Some(v);
                        found_comment = true;
                    }
                    Some(ComField::UsageTerms(v)) => {
                        usage_terms = Some(v);
                        found_comment = true;
                    }
                    Some(ComField::AIConstraints(v)) => {
                        ai_constraints = Some(v);
                        found_comment = true;
                    }
                    Some(ComField::WebStatementOfRights(v)) => {
                        rights_url = Some(v.clone());
                        web_statement_of_rights = Some(v);
                        found_comment = true;
                    }
                    Some(ComField::Creator(v)) => {
                        creator = Some(v);
                        found_comment = true;
                    }
                    Some(ComField::CreditLine(v)) => {
                        credit_line = Some(v);
                        found_comment = true;
                    }
                    Some(ComField::CopyrightOwner(v)) => {
                        copyright_owner = Some(v);
                        found_comment = true;
                    }
                    Some(ComField::LicensorName(v)) => {
                        licensor_name = Some(v);
                        found_comment = true;
                    }
                    Some(ComField::LicensorEmail(v)) => {
                        licensor_email = Some(v);
                        found_comment = true;
                    }
                    Some(ComField::LicensorURL(v)) => {
                        licensor_url = Some(v);
                        found_comment = true;
                    }
                    Some(ComField::MetadataDate(v)) => {
                        metadata_date = Some(v);
                        found_comment = true;
                    }
                    Some(ComField::NoticeAppliedAt(v)) => {
                        notice_applied_at = Some(v);
                        found_comment = true;
                    }
                    None => {}
                }
            }

            let Some(next_pos) = pos.checked_add(2).and_then(|p| p.checked_add(comment_len)) else {
                break;
            };
            pos = next_pos;
            continue;
        }

        if pos + 4 > jpeg_data.len() {
            break;
        }

        let segment_len = u16::from_be_bytes([jpeg_data[pos + 2], jpeg_data[pos + 3]]) as usize;
        let Some(segment_end) = pos.checked_add(2).and_then(|p| p.checked_add(segment_len)) else {
            break;
        };
        if segment_end > jpeg_data.len() {
            break;
        }

        let Some(seg_data_start) = pos.checked_add(4) else {
            break;
        };
        if segment_end > seg_data_start {
            if marker == 0xED {
                let segment_data = &jpeg_data[seg_data_start..segment_end];
                if segment_data.windows(13).any(|w| w == b"Photoshop 3.0\0") {
                    found_iptc = true;
                }
            }

            if marker == 0xE1 {
                let segment_data = &jpeg_data[seg_data_start..segment_end];
                if segment_data
                    .windows(28)
                    .any(|w| w == b"http://ns.adobe.com/xap/1.0/")
                {
                    found_xmp = true;
                }
            }
        }

        pos = segment_end;
    }

    if found_comment {
        channels.push(EvidenceChannel::JpegComment);
    }
    if found_iptc {
        channels.push(EvidenceChannel::JpegIptc);
    }
    if found_xmp {
        channels.push(EvidenceChannel::JpegXmp);
    }

    NoticeFields {
        copyright_holder,
        creator,
        contact,
        rights_url,
        usage_terms,
        ai_constraints,
        license_url,
        web_statement_of_rights,
        credit_line,
        copyright_owner,
        licensor_name,
        licensor_email,
        licensor_url,
        metadata_date,
        notice_applied_at,
    }
}

pub(crate) fn extract_xmp_dmi_from_jpeg_with_limits(
    jpeg_data: &[u8],
    dmi: &mut Option<DmiValue>,
    tdm_reserved: &mut Option<bool>,
    canonical_dmi: &mut Option<DmiValue>,
    legacy_dmi: &mut Option<DmiValue>,
    rights_signal_kind: &mut Option<RightsSignalKind>,
    limits: &ResourceLimits,
) {
    let mut pos = 2;
    while pos + 2 <= jpeg_data.len() {
        if jpeg_data[pos] != 0xFF {
            pos += 1;
            continue;
        }

        let marker = jpeg_data[pos + 1];

        if marker == 0xD9 || marker == 0xDA {
            break;
        }

        if marker == 0x00 {
            pos += 1;
            continue;
        }

        if pos + 4 > jpeg_data.len() {
            break;
        }

        let segment_len = u16::from_be_bytes([jpeg_data[pos + 2], jpeg_data[pos + 3]]) as usize;
        let Some(segment_end) = pos.checked_add(2).and_then(|p| p.checked_add(segment_len)) else {
            break;
        };
        if segment_end > jpeg_data.len() {
            break;
        }

        let Some(seg_data_start) = pos.checked_add(4) else {
            break;
        };
        if marker == 0xE1 && segment_end > seg_data_start {
            let segment_data = &jpeg_data[seg_data_start..segment_end];
            if segment_data.len() > limits.max_xmp_bytes() {
                pos = segment_end;
                continue;
            }
            if segment_data
                .windows(28)
                .any(|w| w == b"http://ns.adobe.com/xap/1.0/")
            {
                if let Ok(xmp_str) = std::str::from_utf8(segment_data) {
                    parse_xmp_for_dmi_with_limits(
                        xmp_str,
                        dmi,
                        tdm_reserved,
                        canonical_dmi,
                        legacy_dmi,
                        rights_signal_kind,
                        limits,
                    );
                }
            }
        }

        pos = segment_end;
    }
}

pub(crate) fn extract_webp_notice(
    webp_data: &[u8],
    channels: &mut Vec<EvidenceChannel>,
    seed: &mut Option<u64>,
) -> NoticeFields {
    let mut copyright_holder: Option<String> = None;
    let mut creator: Option<String> = None;
    let contact: Option<String> = None;
    let mut rights_url: Option<String> = None;
    let mut usage_terms: Option<String> = None;
    let mut ai_constraints: Option<String> = None;
    let mut license_url: Option<String> = None;
    let mut web_statement_of_rights: Option<String> = None;
    let mut credit_line: Option<String> = None;
    let mut copyright_owner: Option<String> = None;
    let mut licensor_name: Option<String> = None;
    let mut licensor_email: Option<String> = None;
    let mut licensor_url: Option<String> = None;
    let mut metadata_date: Option<String> = None;
    let mut notice_applied_at: Option<String> = None;

    let mut pos = 12;
    while pos + 8 <= webp_data.len() {
        let chunk_type = &webp_data[pos..pos + 4];
        let chunk_size = u32::from_le_bytes([
            webp_data[pos + 4],
            webp_data[pos + 5],
            webp_data[pos + 6],
            webp_data[pos + 7],
        ]) as usize;

        let Some(data_start) = pos.checked_add(8) else {
            break;
        };
        let Some(raw_end) = data_start.checked_add(chunk_size) else {
            break;
        };
        if raw_end > webp_data.len() {
            break;
        }
        let data_end = raw_end;
        if data_start > data_end {
            break;
        }

        if chunk_type == b"XMP " && data_end > data_start {
            let data = &webp_data[data_start..data_end];
            if let Ok(xmp_str) = std::str::from_utf8(data) {
                channels.push(EvidenceChannel::WebPXmp);

                let extracted = extract_xmp_properties(xmp_str, None);

                if let Some(value_str) = extracted.protection_seed.as_deref() {
                    if let Ok(s) = value_str.parse::<u64>() {
                        if seed.is_none() {
                            *seed = Some(s);
                        }
                    }
                }

                copyright_holder = extracted.dc_rights.map(|s| {
                    s.trim()
                        .strip_prefix("Copyright (c) ")
                        .unwrap_or(&s)
                        .to_string()
                });
                creator = extracted.dc_creator;
                if let Some(v) = extracted.xmp_rights_web_statement {
                    rights_url = Some(v.clone());
                    license_url = Some(v.clone());
                    web_statement_of_rights = Some(v);
                }
                usage_terms = extracted.xmp_rights_usage_terms;
                ai_constraints = extracted.ai_constraints;
                credit_line = extracted.photoshop_credit;
                copyright_owner = extracted.copyright_owner;
                licensor_name = extracted.licensor_name;
                licensor_email = extracted.licensor_email;
                licensor_url = extracted.licensor_url;
                metadata_date = extracted.xmp_metadata_date;
                notice_applied_at = extracted.notice_applied_at;
            }
        }

        if chunk_type == b"EXIF" && data_end > data_start {
            let data = &webp_data[data_start..data_end];
            channels.push(EvidenceChannel::WebPExif);

            let needle = b"Protection seed: ";
            if let Some(offset) = data.windows(needle.len()).position(|w| w == needle) {
                let start = offset + needle.len();
                let end = data[start..]
                    .iter()
                    .position(|&b| b == b'\0' || b == b'\n')
                    .map(|p| start + p)
                    .unwrap_or(data.len());
                if let Ok(seed_str) = std::str::from_utf8(&data[start..end]) {
                    if let Ok(s) = seed_str.trim().parse::<u64>() {
                        if seed.is_none() {
                            *seed = Some(s);
                        }
                    }
                }
            }
        }

        let Some(next_pos) = data_start
            .checked_add(chunk_size)
            .and_then(|p| p.checked_add(chunk_size & 1))
        else {
            break;
        };
        pos = next_pos;
    }

    NoticeFields {
        copyright_holder,
        creator,
        contact,
        rights_url,
        usage_terms,
        ai_constraints,
        license_url,
        web_statement_of_rights,
        credit_line,
        copyright_owner,
        licensor_name,
        licensor_email,
        licensor_url,
        metadata_date,
        notice_applied_at,
    }
}

pub(crate) fn extract_xmp_dmi_from_webp_with_limits(
    webp_data: &[u8],
    dmi: &mut Option<DmiValue>,
    tdm_reserved: &mut Option<bool>,
    canonical_dmi: &mut Option<DmiValue>,
    legacy_dmi: &mut Option<DmiValue>,
    rights_signal_kind: &mut Option<RightsSignalKind>,
    limits: &ResourceLimits,
) {
    let mut pos = 12;
    while pos + 8 <= webp_data.len() {
        let chunk_type = &webp_data[pos..pos + 4];
        let chunk_size = u32::from_le_bytes([
            webp_data[pos + 4],
            webp_data[pos + 5],
            webp_data[pos + 6],
            webp_data[pos + 7],
        ]) as usize;

        let Some(data_start) = pos.checked_add(8) else {
            break;
        };
        let Some(raw_end) = data_start.checked_add(chunk_size) else {
            break;
        };
        if raw_end > webp_data.len() {
            break;
        }
        let data_end = raw_end;
        if data_start > data_end {
            break;
        }

        if chunk_type == b"XMP " && data_end > data_start {
            let data = &webp_data[data_start..data_end];
            if data.len() > limits.max_xmp_bytes() {
                let Some(next_pos) = data_start
                    .checked_add(chunk_size)
                    .and_then(|p| p.checked_add(chunk_size & 1))
                else {
                    break;
                };
                pos = next_pos;
                continue;
            }
            if let Ok(xmp_str) = std::str::from_utf8(data) {
                parse_xmp_for_dmi_with_limits(
                    xmp_str,
                    dmi,
                    tdm_reserved,
                    canonical_dmi,
                    legacy_dmi,
                    rights_signal_kind,
                    limits,
                );
            }
        }

        let Some(next_pos) = data_start
            .checked_add(chunk_size)
            .and_then(|p| p.checked_add(chunk_size & 1))
        else {
            break;
        };
        pos = next_pos;
    }
}

enum ComField {
    Copyright(String),
    Contact(String),
    License(String),
    UsageTerms(String),
    AIConstraints(String),
    WebStatementOfRights(String),
    Creator(String),
    CreditLine(String),
    CopyrightOwner(String),
    LicensorName(String),
    LicensorEmail(String),
    LicensorURL(String),
    MetadataDate(String),
    NoticeAppliedAt(String),
}

fn parse_com_kv(comment: &str) -> Option<ComField> {
    if let Some(v) = comment.strip_prefix("Copyright: ") {
        return Some(ComField::Copyright(
            v.strip_prefix("Copyright (c) ").unwrap_or(v).to_string(),
        ));
    }
    if let Some(v) = comment.strip_prefix("Contact: ") {
        return Some(ComField::Contact(v.to_string()));
    }
    if let Some(v) = comment.strip_prefix("License: ") {
        return Some(ComField::License(v.to_string()));
    }
    if let Some(v) = comment.strip_prefix("UsageTerms: ") {
        return Some(ComField::UsageTerms(v.to_string()));
    }
    if let Some(v) = comment.strip_prefix("AIConstraints: ") {
        return Some(ComField::AIConstraints(v.to_string()));
    }
    if let Some(v) = comment.strip_prefix("WebStatementOfRights: ") {
        return Some(ComField::WebStatementOfRights(v.to_string()));
    }
    if let Some(v) = comment.strip_prefix("Creator: ") {
        return Some(ComField::Creator(v.to_string()));
    }
    if let Some(v) = comment.strip_prefix("CreditLine: ") {
        return Some(ComField::CreditLine(v.to_string()));
    }
    if let Some(v) = comment.strip_prefix("CopyrightOwner: ") {
        return Some(ComField::CopyrightOwner(v.to_string()));
    }
    if let Some(v) = comment.strip_prefix("LicensorName: ") {
        return Some(ComField::LicensorName(v.to_string()));
    }
    if let Some(v) = comment.strip_prefix("LicensorEmail: ") {
        return Some(ComField::LicensorEmail(v.to_string()));
    }
    if let Some(v) = comment.strip_prefix("LicensorURL: ") {
        return Some(ComField::LicensorURL(v.to_string()));
    }
    if let Some(v) = comment.strip_prefix("MetadataDate: ") {
        return Some(ComField::MetadataDate(v.to_string()));
    }
    if let Some(v) = comment.strip_prefix("NoticeAppliedAt: ") {
        return Some(ComField::NoticeAppliedAt(v.to_string()));
    }
    None
}

fn parse_xmp_for_dmi_with_limits(
    xmp_str: &str,
    dmi: &mut Option<DmiValue>,
    tdm_reserved: &mut Option<bool>,
    canonical_dmi: &mut Option<DmiValue>,
    legacy_dmi: &mut Option<DmiValue>,
    rights_signal_kind: &mut Option<RightsSignalKind>,
    limits: &ResourceLimits,
) {
    let extracted = extract_xmp_properties(xmp_str, Some(limits.max_xml_depth()));
    if extracted.depth_exceeded {
        return;
    }
    let max_props = limits.max_xml_properties();
    let mut props_checked = 0usize;

    if canonical_dmi.is_none() && props_checked < max_props {
        let raw_val = extracted
            .plus_data_mining_attr
            .or(extracted.plus_data_mining_element);
        props_checked += 1;
        if let Some(val) = raw_val {
            match classify_plus_data_mining_value(&val) {
                ParsedDmiRepresentation::CanonicalUri(v) => {
                    *canonical_dmi = Some(v);
                    if rights_signal_kind.is_none() {
                        *rights_signal_kind = Some(RightsSignalKind::CanonicalPlusDataMining);
                    }
                }
                ParsedDmiRepresentation::LegacyBareKey(v) => {
                    if rights_signal_kind.is_none() {
                        *rights_signal_kind = Some(RightsSignalKind::LegacyBarePlusVocabularyKey);
                    }
                    if legacy_dmi.is_none() {
                        *legacy_dmi = Some(v);
                    }
                    if dmi.is_none() {
                        *dmi = Some(v);
                    }
                }
                ParsedDmiRepresentation::Unknown => {}
            }
        }
    }

    if dmi.is_none() && canonical_dmi.is_some() {
        *dmi = *canonical_dmi;
    }

    for value in [
        extracted.iptc_data_mining_attribute,
        extracted.iptc_dmi_prohibited,
        extracted.iptc_dmi_allowed,
        extracted.iptc_dmi,
    ] {
        if legacy_dmi.is_some() || props_checked >= max_props {
            break;
        }
        if let Some(val) = value {
            props_checked += 1;
            apply_legacy_dmi_value(&val, dmi, legacy_dmi, rights_signal_kind);
        }
    }

    if tdm_reserved.is_none() && props_checked < max_props {
        if let Some(val) = extracted.tdm_reserve_tdm {
            *tdm_reserved = Some(val == "1");
            if rights_signal_kind.is_none() {
                *rights_signal_kind = Some(RightsSignalKind::LegacyTdmReservation);
            }
        }
    }
}

fn apply_legacy_dmi_value(
    val: &str,
    dmi: &mut Option<DmiValue>,
    legacy_dmi: &mut Option<DmiValue>,
    rights_signal_kind: &mut Option<RightsSignalKind>,
) {
    if let Some(v) = parse_dmi_value(val) {
        *legacy_dmi = Some(v);
        if dmi.is_none() {
            *dmi = Some(v);
        }
        if rights_signal_kind.is_none() {
            *rights_signal_kind = Some(RightsSignalKind::LegacyStegoEggoDmi);
        }
    }
}

fn parse_dmi_value(val: &str) -> Option<DmiValue> {
    match val {
        "Unspecified" => Some(DmiValue::Unspecified),
        "Allowed" => Some(DmiValue::Allowed),
        "ProhibitedAiMlTraining" => Some(DmiValue::ProhibitedAiMlTraining),
        "ProhibitedGenAiMlTraining" => Some(DmiValue::ProhibitedGenAiMlTraining),
        "ProhibitedExceptSearchEngineIndexing" => {
            Some(DmiValue::ProhibitedExceptSearchEngineIndexing)
        }
        "Prohibited" => Some(DmiValue::Prohibited),
        "ProhibitedSeeConstraints" => Some(DmiValue::ProhibitedSeeConstraints),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{EvidenceStrength, NoticeVerification, VerificationStatus};

    struct ParsedDmi {
        dmi: Option<DmiValue>,
        tdm_reserved: Option<bool>,
        canonical: Option<DmiValue>,
        legacy: Option<DmiValue>,
        kind: RightsSignalKind,
    }

    fn parse_dmi_with_limits(xmp_str: &str, limits: &ResourceLimits) -> ParsedDmi {
        let mut dmi = None;
        let mut tdm_reserved = None;
        let mut canonical_dmi = None;
        let mut legacy_dmi = None;
        let mut rights_signal_kind = None;
        parse_xmp_for_dmi_with_limits(
            xmp_str,
            &mut dmi,
            &mut tdm_reserved,
            &mut canonical_dmi,
            &mut legacy_dmi,
            &mut rights_signal_kind,
            limits,
        );
        ParsedDmi {
            dmi,
            tdm_reserved,
            canonical: canonical_dmi,
            legacy: legacy_dmi,
            kind: rights_signal_kind.unwrap_or(RightsSignalKind::Unknown),
        }
    }

    fn helper_parse_dmi(xmp_str: &str) -> (Option<DmiValue>, Option<DmiValue>, RightsSignalKind) {
        let parsed = parse_dmi_with_limits(xmp_str, &ResourceLimits::default());
        (parsed.canonical, parsed.legacy, parsed.kind)
    }

    #[test]
    fn canonical_plus_datamining_attribute_form() {
        let xmp = r#"plus:DataMining="DMI-PROHIBITED-AIMLTRAINING""#;
        let (canonical, legacy, kind) = helper_parse_dmi(xmp);
        assert_eq!(canonical, None);
        assert_eq!(legacy, Some(DmiValue::ProhibitedAiMlTraining));
        assert_eq!(kind, RightsSignalKind::LegacyBarePlusVocabularyKey);
    }

    #[test]
    fn canonical_plus_datamining_element_form() {
        let xmp = r#"xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/" <plus:DataMining>DMI-PROHIBITED-AIMLTRAINING</plus:DataMining>"#;
        let (canonical, legacy, kind) = helper_parse_dmi(xmp);
        assert_eq!(canonical, None);
        assert_eq!(legacy, Some(DmiValue::ProhibitedAiMlTraining));
        assert_eq!(kind, RightsSignalKind::LegacyBarePlusVocabularyKey);
    }

    #[test]
    fn legacy_iptc_dmi_prohibited() {
        let xmp = r#"Iptc4xmpExt:DMI-Prohibited="ProhibitedAiMlTraining""#;
        let (canonical, legacy, kind) = helper_parse_dmi(xmp);
        assert_eq!(canonical, None);
        assert_eq!(legacy, Some(DmiValue::ProhibitedAiMlTraining));
        assert_eq!(kind, RightsSignalKind::LegacyStegoEggoDmi);
    }

    #[test]
    fn legacy_iptc_dmi_allowed() {
        let xmp = r#"Iptc4xmpExt:DMI-Allowed="Allowed""#;
        let (canonical, legacy, kind) = helper_parse_dmi(xmp);
        assert_eq!(canonical, None);
        assert_eq!(legacy, Some(DmiValue::Allowed));
        assert_eq!(kind, RightsSignalKind::LegacyStegoEggoDmi);
    }

    #[test]
    fn unknown_plus_vocab_key_ignored() {
        let xmp = r#"plus:DataMining="DMI-UNKNOWN-VALUE""#;
        let (canonical, legacy, kind) = helper_parse_dmi(xmp);
        assert_eq!(canonical, None);
        assert_eq!(legacy, None);
        assert_eq!(kind, RightsSignalKind::Unknown);
    }

    #[test]
    fn conflict_between_canonical_and_legacy() {
        let nv = NoticeVerification::builder()
            .dmi(Some(DmiValue::ProhibitedAiMlTraining))
            .rights_signal_kind(RightsSignalKind::CanonicalPlusDataMining)
            .canonical_dmi(Some(DmiValue::ProhibitedAiMlTraining))
            .legacy_dmi(Some(DmiValue::Allowed))
            .build();
        assert!(nv.has_dmi_conflict());
    }

    #[test]
    fn no_conflict_when_same_value() {
        let nv = NoticeVerification::builder()
            .dmi(Some(DmiValue::ProhibitedAiMlTraining))
            .rights_signal_kind(RightsSignalKind::CanonicalPlusDataMining)
            .canonical_dmi(Some(DmiValue::ProhibitedAiMlTraining))
            .legacy_dmi(Some(DmiValue::ProhibitedAiMlTraining))
            .build();
        assert!(!nv.has_dmi_conflict());
    }

    #[test]
    fn no_conflict_when_only_canonical() {
        let nv = NoticeVerification::builder()
            .dmi(Some(DmiValue::ProhibitedAiMlTraining))
            .rights_signal_kind(RightsSignalKind::CanonicalPlusDataMining)
            .canonical_dmi(Some(DmiValue::ProhibitedAiMlTraining))
            .build();
        assert!(!nv.has_dmi_conflict());
    }

    #[test]
    fn rights_signal_kind_bare_key_preferred_over_legacy_iptc() {
        let xmp =
            r#"plus:DataMining="DMI-ALLOWED" Iptc4xmpExt:DMI-Prohibited="ProhibitedAiMlTraining""#;
        let (canonical, legacy, kind) = helper_parse_dmi(xmp);
        assert_eq!(canonical, None);
        assert_eq!(legacy, Some(DmiValue::Allowed));
        assert_eq!(kind, RightsSignalKind::LegacyBarePlusVocabularyKey);
    }

    #[test]
    fn tdm_reservation_fallback() {
        let xmp = r#"tdm:reserve_tdm="1""#;
        let (canonical, legacy, kind) = helper_parse_dmi(xmp);
        assert_eq!(canonical, None);
        assert_eq!(legacy, None);
        assert_eq!(kind, RightsSignalKind::LegacyTdmReservation);
    }

    #[test]
    fn canonical_dmi_prefers_attribute_over_element() {
        let xmp = r#"plus:DataMining="DMI-ALLOWED""#;
        let (canonical, _, _) = helper_parse_dmi(xmp);
        assert_eq!(canonical, None);
    }

    #[test]
    fn builder_produces_correct_result_regardless_of_field_order() {
        let a = NoticeVerification::builder()
            .copyright_holder(Some("Alice".into()))
            .dmi(Some(DmiValue::ProhibitedAiMlTraining))
            .rights_signal_kind(RightsSignalKind::CanonicalPlusDataMining)
            .authenticated(true)
            .stego_status(VerificationStatus::Verified)
            .evidence_strength(EvidenceStrength::MetadataNoticeAndAuthenticatedProvenance)
            .channels(vec![EvidenceChannel::DctPayload])
            .build();

        let b = NoticeVerification::builder()
            .evidence_strength(EvidenceStrength::MetadataNoticeAndAuthenticatedProvenance)
            .channels(vec![EvidenceChannel::DctPayload])
            .stego_status(VerificationStatus::Verified)
            .authenticated(true)
            .rights_signal_kind(RightsSignalKind::CanonicalPlusDataMining)
            .dmi(Some(DmiValue::ProhibitedAiMlTraining))
            .copyright_holder(Some("Alice".into()))
            .build();

        assert_eq!(a.copyright_holder(), b.copyright_holder());
        assert_eq!(a.dmi(), b.dmi());
        assert_eq!(a.rights_signal_kind(), b.rights_signal_kind());
        assert_eq!(a.authenticated(), b.authenticated());
        assert_eq!(a.stego_status(), b.stego_status());
        assert_eq!(a.evidence_strength(), b.evidence_strength());
        assert_eq!(a.channels(), b.channels());
    }

    #[test]
    fn xml_depth_with_limits_rejects_dmi_beyond_limit() {
        let xmp = r#"<rdf:RDF xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/"><rdf:Description><plus:DataMining>DMI-ALLOWED</plus:DataMining></rdf:Description></rdf:RDF>"#;
        let shallow =
            parse_dmi_with_limits(xmp, &ResourceLimits::builder().max_xml_depth(2).build());
        assert!(shallow.canonical.is_none());
        assert!(shallow.legacy.is_none());
        assert_eq!(shallow.kind, RightsSignalKind::Unknown);

        let default = parse_dmi_with_limits(xmp, &ResourceLimits::default());
        assert_eq!(default.legacy, Some(DmiValue::Allowed));
        assert_eq!(default.kind, RightsSignalKind::LegacyBarePlusVocabularyKey);
    }

    #[test]
    fn xml_properties_budget_preserves_lookup_order() {
        let plus = r#"plus:DataMining="DMI-ALLOWED""#;
        let zero = parse_dmi_with_limits(
            plus,
            &ResourceLimits::builder().max_xml_properties(0).build(),
        );
        assert_eq!(zero.legacy, None);
        assert_eq!(zero.kind, RightsSignalKind::Unknown);

        let one = parse_dmi_with_limits(
            plus,
            &ResourceLimits::builder().max_xml_properties(1).build(),
        );
        assert_eq!(one.legacy, Some(DmiValue::Allowed));
        assert_eq!(one.kind, RightsSignalKind::LegacyBarePlusVocabularyKey);

        let iptc = r#"Iptc4xmpExt:DMI-Prohibited="ProhibitedAiMlTraining""#;
        let one = parse_dmi_with_limits(
            iptc,
            &ResourceLimits::builder().max_xml_properties(1).build(),
        );
        assert_eq!(one.legacy, None);
        assert_eq!(one.kind, RightsSignalKind::Unknown);
        let two = parse_dmi_with_limits(
            iptc,
            &ResourceLimits::builder().max_xml_properties(2).build(),
        );
        assert_eq!(two.legacy, Some(DmiValue::ProhibitedAiMlTraining));
        assert_eq!(two.kind, RightsSignalKind::LegacyStegoEggoDmi);

        let tdm = r#"tdm:reserve_tdm="1""#;
        let one = parse_dmi_with_limits(
            tdm,
            &ResourceLimits::builder().max_xml_properties(1).build(),
        );
        assert_eq!(one.tdm_reserved, None);
        let two = parse_dmi_with_limits(
            tdm,
            &ResourceLimits::builder().max_xml_properties(2).build(),
        );
        assert_eq!(two.tdm_reserved, Some(true));
        assert_eq!(two.kind, RightsSignalKind::LegacyTdmReservation);
    }

    #[test]
    fn alternate_namespace_prefixes_resolve_for_dmi() {
        let plus = r#"<rdf:Description xmlns:p="http://ns.useplus.org/ldf/xmp/1.0/" p:DataMining="DMI-ALLOWED"/>"#;
        let parsed = parse_dmi_with_limits(plus, &ResourceLimits::default());
        assert_eq!(parsed.legacy, Some(DmiValue::Allowed));
        assert_eq!(parsed.kind, RightsSignalKind::LegacyBarePlusVocabularyKey);

        let canonical = r#"<rdf:Description xmlns:p="http://ns.useplus.org/ldf/xmp/1.0/" p:DataMining="http://ns.useplus.org/ldf/vocab/DMI-ALLOWED"/>"#;
        let parsed = parse_dmi_with_limits(canonical, &ResourceLimits::default());
        assert_eq!(parsed.canonical, Some(DmiValue::Allowed));
        assert_eq!(parsed.dmi, Some(DmiValue::Allowed));
        assert_eq!(parsed.kind, RightsSignalKind::CanonicalPlusDataMining);

        let iptc = r#"<rdf:Description xmlns:i="http://iptc.org/std/Iptc4xmpExt/2008-02-29/" i:DMI-Prohibited="ProhibitedAiMlTraining"/>"#;
        let parsed = parse_dmi_with_limits(iptc, &ResourceLimits::default());
        assert_eq!(parsed.legacy, Some(DmiValue::ProhibitedAiMlTraining));
        assert_eq!(parsed.kind, RightsSignalKind::LegacyStegoEggoDmi);
    }

    #[test]
    fn malformed_markup_still_recovers_dmi_attribute() {
        let xmp = r#"<rdf:Description plus:DataMining="DMI-ALLOWED" broken"#;
        let parsed = parse_dmi_with_limits(xmp, &ResourceLimits::default());
        assert_eq!(parsed.legacy, Some(DmiValue::Allowed));
    }

    #[test]
    fn entity_decoded_dmi_attribute_is_classified() {
        let xmp = r#"Iptc4xmpExt:DMI-Prohibited="Prohibited&#65;iMlTraining""#;
        let parsed = parse_dmi_with_limits(xmp, &ResourceLimits::default());
        assert_eq!(parsed.legacy, Some(DmiValue::ProhibitedAiMlTraining));
        assert_eq!(parsed.kind, RightsSignalKind::LegacyStegoEggoDmi);
    }

    #[test]
    fn builder_defaults_are_sensible() {
        let nv = NoticeVerification::builder().build();
        assert!(nv.copyright_holder().is_none());
        assert!(nv.creator().is_none());
        assert!(nv.contact().is_none());
        assert!(nv.rights_url().is_none());
        assert!(nv.usage_terms().is_none());
        assert!(nv.ai_constraints().is_none());
        assert!(nv.dmi().is_none());
        assert!(nv.tdm_reserved().is_none());
        assert_eq!(nv.rights_signal_kind(), RightsSignalKind::Unknown);
        assert!(nv.canonical_dmi().is_none());
        assert!(nv.legacy_dmi().is_none());
        assert!(nv.protection_seed().is_none());
        assert_eq!(nv.stego_status(), VerificationStatus::NotFound);
        assert!(nv.stego_payload().is_none());
        assert!(!nv.authenticated());
        assert_eq!(nv.evidence_strength(), EvidenceStrength::NoNoticeFound);
        assert!(nv.channels().is_empty());
        assert!(!nv.has_notice());
        assert!(!nv.has_dmi_conflict());
    }

    fn png_chunk(chunk_type: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut chunk = Vec::new();
        chunk.extend_from_slice(&(data.len() as u32).to_be_bytes());
        chunk.extend_from_slice(chunk_type);
        chunk.extend_from_slice(data);
        chunk.extend_from_slice(&[0, 0, 0, 0]);
        chunk
    }

    fn png_with_chunks(chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut bytes = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        for (chunk_type, data) in chunks {
            bytes.extend_from_slice(&png_chunk(chunk_type, data));
        }
        bytes.extend_from_slice(&png_chunk(b"IEND", &[]));
        bytes
    }

    fn text_chunk(key: &str, value: &str) -> Vec<u8> {
        let mut data = key.as_bytes().to_vec();
        data.push(0);
        data.extend_from_slice(value.as_bytes());
        data
    }

    fn xmp_itxt_data() -> Vec<u8> {
        let mut data = b"XML:com.adobe.xmp\0\0\0".to_vec();
        data.extend_from_slice(b"<rdf:Description/>");
        data
    }

    #[test]
    fn png_extracts_named_fields_when_text_precedes_xmp() {
        let png = png_with_chunks(&[
            (b"tEXt", text_chunk("Copyright", "Copyright (c) Acme Corp")),
            (
                b"tEXt",
                text_chunk("License", "https://example.com/license"),
            ),
            (b"iTXt", xmp_itxt_data()),
        ]);
        let mut channels = Vec::new();
        let mut seed = None;
        let fields = extract_png_notice(&png, &mut channels, &mut seed);
        assert_eq!(fields.copyright_holder.as_deref(), Some("Acme Corp"));
        assert_eq!(
            fields.license_url.as_deref(),
            Some("https://example.com/license")
        );
        assert!(channels.contains(&EvidenceChannel::PngText));
        assert!(channels.contains(&EvidenceChannel::PngXmp));
    }

    #[test]
    fn png_detects_xmp_when_it_precedes_text() {
        let png = png_with_chunks(&[
            (b"iTXt", xmp_itxt_data()),
            (b"tEXt", text_chunk("Copyright", "Copyright (c) Acme Corp")),
        ]);
        let mut channels = Vec::new();
        let mut seed = None;
        let fields = extract_png_notice(&png, &mut channels, &mut seed);
        assert_eq!(fields.copyright_holder.as_deref(), Some("Acme Corp"));
        assert!(channels.contains(&EvidenceChannel::PngText));
        assert!(channels.contains(&EvidenceChannel::PngXmp));
    }

    fn jpeg_segment(marker: u8, payload: &[u8]) -> Vec<u8> {
        let mut segment = vec![0xFF, marker];
        segment.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        segment.extend_from_slice(payload);
        segment
    }

    #[test]
    fn jpeg_extracts_named_notice_fields_and_channels() {
        let mut jpeg = vec![0xFF, 0xD8];
        jpeg.extend_from_slice(&jpeg_segment(0xFE, b"Copyright: Copyright (c) Acme Corp"));
        jpeg.extend_from_slice(&jpeg_segment(0xFE, b"Contact: legal@example.com"));
        jpeg.extend_from_slice(&jpeg_segment(0xFE, b"License: https://example.com/license"));
        jpeg.extend_from_slice(&jpeg_segment(0xE1, b"http://ns.adobe.com/xap/1.0/"));
        jpeg.extend_from_slice(&[0xFF, 0xD9]);
        let mut channels = Vec::new();
        let mut seed = None;
        let fields = extract_jpeg_notice(&jpeg, &mut channels, &mut seed);
        assert_eq!(fields.copyright_holder.as_deref(), Some("Acme Corp"));
        assert_eq!(fields.contact.as_deref(), Some("legal@example.com"));
        assert_eq!(
            fields.license_url.as_deref(),
            Some("https://example.com/license")
        );
        assert!(channels.contains(&EvidenceChannel::JpegComment));
        assert!(channels.contains(&EvidenceChannel::JpegXmp));
    }

    fn webp_chunk(chunk_type: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut chunk = Vec::new();
        chunk.extend_from_slice(chunk_type);
        chunk.extend_from_slice(&(data.len() as u32).to_le_bytes());
        chunk.extend_from_slice(data);
        if data.len() % 2 == 1 {
            chunk.push(0);
        }
        chunk
    }

    fn webp_with_xmp(xmp: &[u8]) -> Vec<u8> {
        let mut webp = b"RIFF".to_vec();
        webp.extend_from_slice(&0u32.to_le_bytes());
        webp.extend_from_slice(b"WEBP");
        webp.extend_from_slice(&webp_chunk(b"XMP ", xmp));
        webp
    }

    #[test]
    fn webp_extracts_named_notice_fields() {
        let xmp = b"<rdf:Description><dc:rights><rdf:Alt><rdf:li xml:lang=\"x-default\">Copyright (c) Acme Corp</rdf:li></rdf:Alt></dc:rights><xmpRights:WebStatement>https://example.com/license</xmpRights:WebStatement><dc:creator><rdf:Seq><rdf:li>Acme</rdf:li></rdf:Seq></dc:creator></rdf:Description>";
        let mut webp = b"RIFF".to_vec();
        webp.extend_from_slice(&0u32.to_le_bytes());
        webp.extend_from_slice(b"WEBP");
        webp.extend_from_slice(&webp_chunk(b"XMP ", xmp));
        let mut channels = Vec::new();
        let mut seed = None;
        let fields = extract_webp_notice(&webp, &mut channels, &mut seed);
        assert_eq!(fields.copyright_holder.as_deref(), Some("Acme Corp"));
        assert_eq!(fields.creator.as_deref(), Some("Acme"));
        assert_eq!(
            fields.license_url.as_deref(),
            Some("https://example.com/license")
        );
        assert!(channels.contains(&EvidenceChannel::WebPXmp));
    }

    fn extract_dmi_from_webp(xmp: &[u8], limits: &ResourceLimits) -> ParsedDmi {
        let webp = webp_with_xmp(xmp);
        let mut dmi = None;
        let mut tdm_reserved = None;
        let mut canonical = None;
        let mut legacy = None;
        let mut kind = None;
        extract_xmp_dmi_from_webp_with_limits(
            &webp,
            &mut dmi,
            &mut tdm_reserved,
            &mut canonical,
            &mut legacy,
            &mut kind,
            limits,
        );
        ParsedDmi {
            dmi,
            tdm_reserved,
            canonical,
            legacy,
            kind: kind.unwrap_or(RightsSignalKind::Unknown),
        }
    }

    #[test]
    fn webp_extracts_all_notice_fields_with_namespace_aware_extractor() {
        let xmp = b"<rdf:Description xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:d=\"http://purl.org/dc/elements/1.1/\" xmlns:xr=\"http://ns.adobe.com/xap/1.0/rights/\" xmlns:s=\"https://github.com/eggstack/stegoeggo\" xmlns:ps=\"http://ns.adobe.com/photoshop/1.0/\" xmlns:xm=\"http://ns.adobe.com/xap/1.0/\" s:ProtectionSeed=\"4242\"><d:rights><rdf:Alt><rdf:li xml:lang=\"x-default\">Copyright (c) Acme &amp; Co</rdf:li></rdf:Alt></d:rights><d:creator><rdf:Seq><rdf:li>Acme</rdf:li></rdf:Seq></d:creator><xr:WebStatement><![CDATA[https://example.com/license?a=1&b=2]]></xr:WebStatement><xr:UsageTerms><rdf:Alt><rdf:li>No AI &amp; no resale</rdf:li></rdf:Alt></xr:UsageTerms><s:AIConstraints>Prohibited</s:AIConstraints><ps:Credit>Photo &amp; Studio</ps:Credit><s:CopyrightOwner>Acme Corp</s:CopyrightOwner><s:LicensorName>Legal Team</s:LicensorName><s:LicensorEmail>legal@example.com</s:LicensorEmail><s:LicensorURL>https://example.com/licensing</s:LicensorURL><xm:MetadataDate>2026-12-30</xm:MetadataDate><s:NoticeAppliedAt>2026-12-30T00:00:00Z</s:NoticeAppliedAt></rdf:Description>";
        let webp = webp_with_xmp(xmp);
        let mut channels = Vec::new();
        let mut seed = None;
        let fields = extract_webp_notice(&webp, &mut channels, &mut seed);
        assert_eq!(fields.copyright_holder.as_deref(), Some("Acme & Co"));
        assert_eq!(fields.creator.as_deref(), Some("Acme"));
        assert_eq!(
            fields.rights_url.as_deref(),
            Some("https://example.com/license?a=1&b=2")
        );
        assert_eq!(fields.license_url, fields.rights_url);
        assert_eq!(fields.web_statement_of_rights, fields.rights_url);
        assert_eq!(fields.usage_terms.as_deref(), Some("No AI & no resale"));
        assert_eq!(fields.ai_constraints.as_deref(), Some("Prohibited"));
        assert_eq!(fields.credit_line.as_deref(), Some("Photo & Studio"));
        assert_eq!(fields.copyright_owner.as_deref(), Some("Acme Corp"));
        assert_eq!(fields.licensor_name.as_deref(), Some("Legal Team"));
        assert_eq!(fields.licensor_email.as_deref(), Some("legal@example.com"));
        assert_eq!(
            fields.licensor_url.as_deref(),
            Some("https://example.com/licensing")
        );
        assert_eq!(fields.metadata_date.as_deref(), Some("2026-12-30"));
        assert_eq!(
            fields.notice_applied_at.as_deref(),
            Some("2026-12-30T00:00:00Z")
        );
        assert_eq!(seed, Some(4242));
        assert!(channels.contains(&EvidenceChannel::WebPXmp));
    }

    #[test]
    fn webp_dmi_respects_depth_limit_and_resolves_prefixes() {
        let xmp = b"<rdf:Description xmlns:p=\"http://ns.useplus.org/ldf/xmp/1.0/\" p:DataMining=\"http://ns.useplus.org/ldf/vocab/DMI-ALLOWED\"/>";
        let parsed = extract_dmi_from_webp(xmp, &ResourceLimits::default());
        assert_eq!(parsed.canonical, Some(DmiValue::Allowed));
        assert_eq!(parsed.kind, RightsSignalKind::CanonicalPlusDataMining);

        let nested = b"<rdf:RDF><rdf:Description xmlns:p=\"http://ns.useplus.org/ldf/xmp/1.0/\" p:DataMining=\"DMI-ALLOWED\"></rdf:Description></rdf:RDF>";
        let shallow =
            extract_dmi_from_webp(nested, &ResourceLimits::builder().max_xml_depth(1).build());
        assert!(shallow.canonical.is_none());
        assert!(shallow.legacy.is_none());
        assert_eq!(shallow.kind, RightsSignalKind::Unknown);
    }
}

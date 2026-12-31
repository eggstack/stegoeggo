use quick_xml::events::attributes::Attribute;
use quick_xml::events::Event;
use quick_xml::name::ResolveResult;
use quick_xml::reader::NsReader;

use crate::error::{Error, Result};

pub(crate) const PLUS_NAMESPACE: &str = "http://ns.useplus.org/ldf/xmp/1.0/";
pub(crate) const STEGOEGGO_NAMESPACE: &str = "https://github.com/eggstack/stegoeggo";
pub(crate) const RDF_NAMESPACE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const DC_NAMESPACE: &str = "http://purl.org/dc/elements/1.1/";
const XMP_RIGHTS_NAMESPACE: &str = "http://ns.adobe.com/xap/1.0/rights/";
const XMP_NAMESPACE: &str = "http://ns.adobe.com/xap/1.0/";
const PHOTOSHOP_NAMESPACE: &str = "http://ns.adobe.com/photoshop/1.0/";
const IPTC_EXT_NAMESPACE: &str = "http://iptc.org/std/Iptc4xmpExt/2008-02-29/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnedField {
    pub namespace_uri: &'static str,
    pub local_name: &'static str,
}

impl OwnedField {
    const fn new(namespace_uri: &'static str, local_name: &'static str) -> Self {
        Self {
            namespace_uri,
            local_name,
        }
    }
}

pub(crate) const OWNED_FIELDS: &[OwnedField] = &[
    OwnedField::new(PLUS_NAMESPACE, "DataMining"),
    OwnedField::new(PLUS_NAMESPACE, "OtherConstraints"),
    OwnedField::new(STEGOEGGO_NAMESPACE, "ProtectionSeed"),
    OwnedField::new(STEGOEGGO_NAMESPACE, "ProtectionLevel"),
    OwnedField::new(STEGOEGGO_NAMESPACE, "RightsPolicy"),
    OwnedField::new(STEGOEGGO_NAMESPACE, "AIConstraints"),
    OwnedField::new(STEGOEGGO_NAMESPACE, "CopyrightOwner"),
    OwnedField::new(STEGOEGGO_NAMESPACE, "LicensorName"),
    OwnedField::new(STEGOEGGO_NAMESPACE, "LicensorEmail"),
    OwnedField::new(STEGOEGGO_NAMESPACE, "LicensorURL"),
    OwnedField::new(STEGOEGGO_NAMESPACE, "NoticeAppliedAt"),
];

fn is_owned_field(uri: &[u8], local: &[u8]) -> bool {
    let uri_str = match std::str::from_utf8(uri) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let local_str = match std::str::from_utf8(local) {
        Ok(s) => s,
        Err(_) => return false,
    };
    OWNED_FIELDS
        .iter()
        .any(|f| f.namespace_uri == uri_str && f.local_name == local_str)
}

#[derive(Debug, Clone)]
pub(crate) struct PreservedDescription {
    pub xml: Vec<u8>,
    #[allow(dead_code)]
    pub has_unrelated: bool,
}

fn xmp_xml_error(e: quick_xml::Error) -> Error {
    Error::Metadata(format!("XMP XML error: {}", e))
}

fn xmp_attr_error(e: quick_xml::events::attributes::AttrError) -> Error {
    Error::Metadata(format!("XMP attribute error: {}", e))
}

fn xmp_internal_error(msg: &str) -> Error {
    Error::Metadata(format!("XMP internal state error: {}", msg))
}

fn is_xmlns_attr(key: &[u8]) -> bool {
    key.starts_with(b"xmlns:") || key == b"xmlns"
}

fn is_xml_lang_attr(key: &[u8]) -> bool {
    key.starts_with(b"xml:") && key.len() > 4
}

#[derive(Debug, Clone, Default)]
struct NsStack {
    frames: Vec<Vec<(Vec<u8>, Vec<u8>)>>,
}

impl NsStack {
    fn new() -> Self {
        Self {
            frames: vec![Vec::new()],
        }
    }

    fn push_frame(&mut self) {
        let parent = self.frames.last().cloned().unwrap_or_default();
        self.frames.push(parent);
    }

    fn pop_frame(&mut self) {
        if self.frames.len() > 1 {
            self.frames.pop();
        }
    }

    fn set_base_frame(&mut self, bindings: Vec<(Vec<u8>, Vec<u8>)>) {
        self.frames[0] = bindings.into_iter().rev().collect();
    }

    fn declare(&mut self, prefix: &[u8], uri: &[u8]) {
        if let Some(frame) = self.frames.last_mut() {
            frame.retain(|(p, _)| p.as_slice() != prefix);
            frame.push((prefix.to_vec(), uri.to_vec()));
        }
    }

    fn lookup(&self, prefix: &[u8]) -> Option<Vec<u8>> {
        for frame in self.frames.iter().rev() {
            for (p, uri) in frame.iter().rev() {
                if p.as_slice() == prefix {
                    return Some(uri.clone());
                }
            }
        }
        None
    }

    fn snapshot(&self) -> Vec<(Vec<u8>, Vec<u8>)> {
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for frame in self.frames.iter().rev() {
            for (p, uri) in frame.iter().rev() {
                if seen.insert(p.clone()) {
                    out.push((p.clone(), uri.clone()));
                }
            }
        }
        out
    }
}

fn extract_prefix(key: &[u8]) -> &[u8] {
    if let Some(colon_pos) = key.iter().position(|&b| b == b':') {
        &key[..colon_pos]
    } else {
        &[]
    }
}

fn capture_resolver_bindings(reader: &NsReader<&[u8]>) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut out = Vec::new();
    let bindings: Vec<_> = reader.resolver().bindings().collect();
    for (prefix_decl, ns) in bindings {
        if let quick_xml::name::PrefixDeclaration::Named(prefix) = prefix_decl {
            if prefix.is_empty() {
                continue;
            }
            out.push((prefix.to_vec(), ns.as_ref().to_vec()));
        }
    }
    out
}

fn extract_local(key: &[u8]) -> &[u8] {
    if let Some(colon_pos) = key.iter().position(|&b| b == b':') {
        &key[colon_pos + 1..]
    } else {
        key
    }
}

fn attribute_is_owned(attr: &Attribute, ns_stack: &NsStack) -> bool {
    let key = attr.key.as_ref();
    if is_xmlns_attr(key) || is_xml_lang_attr(key) {
        return false;
    }
    let prefix = extract_prefix(key);
    if prefix.is_empty() || prefix == b"xml" || prefix == b"xmlns" {
        return false;
    }
    if let Some(uri) = ns_stack.lookup(prefix) {
        is_owned_field(&uri, extract_local(key))
    } else {
        false
    }
}

fn start_element_is_owned(start: &[u8], ns_stack: &NsStack) -> bool {
    let prefix = extract_prefix(start);
    if prefix.is_empty() || prefix == b"xml" || prefix == b"xmlns" {
        return false;
    }
    if let Some(uri) = ns_stack.lookup(prefix) {
        is_owned_field(&uri, extract_local(start))
    } else {
        false
    }
}

fn attr_raw_value(attr: &Attribute, reader: &NsReader<&[u8]>) -> Result<Vec<u8>> {
    let v = attr
        .decoded_and_normalized_value(quick_xml::XmlVersion::Implicit1_0, reader.decoder())
        .map_err(xmp_xml_error)?;
    Ok(v.into_owned().into_bytes())
}

fn escape_attr_value(value: &[u8], out: &mut Vec<u8>) {
    for &b in value {
        if matches!(b, 0x00..=0x08 | 0x0B..=0x0C | 0x0E..=0x1F | 0x7F) {
            continue;
        }
        match b {
            b'&' => out.extend_from_slice(b"&amp;"),
            b'<' => out.extend_from_slice(b"&lt;"),
            b'>' => out.extend_from_slice(b"&gt;"),
            b'"' => out.extend_from_slice(b"&quot;"),
            b'\'' => out.extend_from_slice(b"&apos;"),
            _ => out.push(b),
        }
    }
}

pub(crate) fn escape_metadata_value(value: &str) -> String {
    let mut out = Vec::with_capacity(value.len());
    escape_attr_value(value.as_bytes(), &mut out);
    String::from_utf8_lossy(&out).into_owned()
}

fn escape_text_value(value: &[u8], out: &mut Vec<u8>) {
    for &b in value {
        if matches!(b, 0x00..=0x08 | 0x0B..=0x0C | 0x0E..=0x1F | 0x7F) {
            continue;
        }
        match b {
            b'&' => out.extend_from_slice(b"&amp;"),
            b'<' => out.extend_from_slice(b"&lt;"),
            b'>' => out.extend_from_slice(b"&gt;"),
            _ => out.push(b),
        }
    }
}

fn append_xml_reference(
    reference: &quick_xml::events::BytesRef<'_>,
    out: &mut Vec<u8>,
) -> Result<()> {
    let character = reference
        .resolve_char_ref()
        .map_err(|e| Error::Metadata(format!("Invalid XML character reference: {}", e)))?
        .or_else(|| match &reference[..] {
            b"amp" => Some('&'),
            b"lt" => Some('<'),
            b"gt" => Some('>'),
            b"apos" => Some('\''),
            b"quot" => Some('"'),
            _ => None,
        })
        .ok_or_else(|| Error::Metadata("Unknown XML entity reference".to_string()))?;

    let valid = matches!(character, '\u{9}' | '\u{a}' | '\u{d}')
        || ('\u{20}'..='\u{d7ff}').contains(&character)
        || ('\u{e000}'..='\u{fffd}').contains(&character)
        || ('\u{10000}'..='\u{10ffff}').contains(&character);
    if !valid {
        return Err(Error::Metadata(
            "XML character reference resolves to an illegal XML 1.0 character".to_string(),
        ));
    }

    let mut encoded = [0; 4];
    let value = character.encode_utf8(&mut encoded);
    escape_text_value(value.as_bytes(), out);
    Ok(())
}

fn append_attr(out: &mut Vec<u8>, key: &[u8], value: &[u8]) {
    out.push(b' ');
    out.extend_from_slice(key);
    out.extend_from_slice(b"=\"");
    escape_attr_value(value, out);
    out.push(b'"');
}

/// Remove owned fields from an XMP packet and return preserved descriptions in order.
pub(crate) fn filter_xmp_packet(packet: &[u8]) -> Result<Vec<PreservedDescription>> {
    filter_xmp_packet_with_limits(packet, &crate::resource_limits::ResourceLimits::default())
}

fn is_rdf_qualified(
    reader: &NsReader<&[u8]>,
    name: quick_xml::name::QName<'_>,
    local: &[u8],
    expected_local: &str,
) -> bool {
    if !local_name_eq(local, expected_local) {
        return false;
    }
    matches!(
        reader.resolver().resolve_element(name).0,
        ResolveResult::Bound(ns) if ns.as_ref() == RDF_NAMESPACE.as_bytes()
    )
}

struct FilterState {
    descriptions: Vec<PreservedDescription>,
    current_out: Option<Vec<u8>>,
    in_description: bool,
    description_has_unrelated: bool,
    owned_depth: usize,
    ns_stack: NsStack,
    xml_depth: usize,
    property_count: usize,
}

impl FilterState {
    fn new() -> Self {
        Self {
            descriptions: Vec::new(),
            current_out: None,
            in_description: false,
            description_has_unrelated: false,
            owned_depth: 0,
            ns_stack: NsStack::new(),
            xml_depth: 0,
            property_count: 0,
        }
    }

    fn count_properties(
        &mut self,
        attr_count: usize,
        limits: &crate::resource_limits::ResourceLimits,
    ) -> Result<()> {
        self.property_count += 1;
        self.property_count = self.property_count.saturating_add(attr_count);
        if self.property_count > limits.max_xml_properties() {
            return Err(Error::ContainerLimitExceeded {
                kind: "XML properties",
                count: self.property_count,
                limit: limits.max_xml_properties(),
            });
        }
        Ok(())
    }

    fn declare_namespace_attrs(
        &mut self,
        start: &quick_xml::events::BytesStart<'_>,
        reader: &NsReader<&[u8]>,
    ) -> Result<()> {
        for attr_res in start.attributes() {
            let attr = attr_res.map_err(xmp_attr_error)?;
            let key = attr.key.as_ref();
            if is_xmlns_attr(key) {
                let value = attr_raw_value(&attr, reader)?;
                let prefix = if key == b"xmlns" {
                    Vec::new()
                } else if key.starts_with(b"xmlns:") {
                    key[6..].to_vec()
                } else {
                    continue;
                };
                self.ns_stack.declare(&prefix, &value);
            }
        }
        Ok(())
    }

    fn handle_decl(&self) -> Result<()> {
        if self.in_description {
            return Err(Error::Metadata(
                "XML declaration inside rdf:Description is not allowed".to_string(),
            ));
        }
        Ok(())
    }

    fn handle_start(
        &mut self,
        start: &quick_xml::events::BytesStart<'_>,
        reader: &NsReader<&[u8]>,
        limits: &crate::resource_limits::ResourceLimits,
    ) -> Result<()> {
        self.xml_depth += 1;
        if self.xml_depth > limits.max_xml_depth() {
            return Err(Error::ContainerLimitExceeded {
                kind: "XML depth",
                count: self.xml_depth,
                limit: limits.max_xml_depth(),
            });
        }
        let attr_count = start.attributes().count();
        self.count_properties(attr_count, limits)?;

        let local = start.local_name();
        let local_str = local.as_ref();
        let is_rdf = is_rdf_qualified(reader, start.name(), local_str, "RDF");
        let is_desc = is_rdf_qualified(reader, start.name(), local_str, "Description");

        if !self.in_description && !is_rdf && !is_desc {
            return Ok(());
        }

        if !self.in_description {
            if is_rdf {
                return Ok(());
            }
            self.in_description = true;
            self.description_has_unrelated = false;
            self.owned_depth = 0;

            let inherited = capture_resolver_bindings(reader);
            self.ns_stack.set_base_frame(inherited);
            self.ns_stack.push_frame();
            self.declare_namespace_attrs(start, reader)?;

            let mut out = Vec::new();
            append_description_open(&mut out, start, &self.ns_stack, reader, false)?;
            self.current_out = Some(out);
        } else {
            self.ns_stack.push_frame();
            self.declare_namespace_attrs(start, reader)?;
            if self.owned_depth > 0 {
                self.owned_depth += 1;
            } else if start_element_is_owned(start.name().as_ref(), &self.ns_stack) {
                self.owned_depth = 1;
            } else {
                self.description_has_unrelated = true;
                let out = self
                    .current_out
                    .as_mut()
                    .ok_or_else(|| xmp_internal_error("writer missing"))?;
                append_start(out, start, &self.ns_stack, reader)?;
            }
        }
        Ok(())
    }

    fn handle_empty(
        &mut self,
        empty: &quick_xml::events::BytesStart<'_>,
        reader: &NsReader<&[u8]>,
        limits: &crate::resource_limits::ResourceLimits,
    ) -> Result<()> {
        let local = empty.local_name();
        let local_str = local.as_ref();
        let is_rdf = is_rdf_qualified(reader, empty.name(), local_str, "RDF");
        let is_desc = is_rdf_qualified(reader, empty.name(), local_str, "Description");

        if !self.in_description && !is_rdf && !is_desc {
            return Ok(());
        }
        if !self.in_description && is_rdf {
            return Ok(());
        }
        let attr_count = empty.attributes().count();
        self.count_properties(attr_count, limits)?;
        if self.xml_depth + 1 > limits.max_xml_depth() {
            return Err(Error::ContainerLimitExceeded {
                kind: "XML depth",
                count: self.xml_depth + 1,
                limit: limits.max_xml_depth(),
            });
        }

        if !self.in_description {
            let inherited = capture_resolver_bindings(reader);
            self.ns_stack.set_base_frame(inherited);
        }

        self.ns_stack.push_frame();
        self.declare_namespace_attrs(empty, reader)?;

        if !self.in_description {
            let has_unrelated_attr = empty.attributes().any(|a| {
                a.as_ref().is_ok_and(|attr| {
                    let key = attr.key.as_ref();
                    !(is_xmlns_attr(key) || is_xml_lang_attr(key))
                        && !attribute_is_owned(attr, &self.ns_stack)
                })
            });
            let mut out = Vec::new();
            append_description_open(&mut out, empty, &self.ns_stack, reader, true)?;
            if has_unrelated_attr {
                self.descriptions.push(PreservedDescription {
                    xml: out,
                    has_unrelated: true,
                });
            }
            self.ns_stack.pop_frame();
        } else if self.owned_depth > 0 {
            self.ns_stack.pop_frame();
        } else {
            let owned = start_element_is_owned(empty.name().as_ref(), &self.ns_stack);
            if !owned {
                self.description_has_unrelated = true;
                let out = self
                    .current_out
                    .as_mut()
                    .ok_or_else(|| xmp_internal_error("writer missing"))?;
                append_empty(out, empty, &self.ns_stack, reader)?;
            }
            self.ns_stack.pop_frame();
        }
        Ok(())
    }

    fn handle_text(&mut self, text: &quick_xml::events::BytesText<'_>) -> Result<()> {
        if self.in_description && self.owned_depth == 0 {
            let bytes: &[u8] = text.as_ref();
            let has_meaningful = !bytes
                .iter()
                .all(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'));
            if has_meaningful {
                self.description_has_unrelated = true;
            }
            let out = self
                .current_out
                .as_mut()
                .ok_or_else(|| xmp_internal_error("writer missing"))?;
            escape_text_value(bytes, out);
        }
        Ok(())
    }

    fn handle_end(
        &mut self,
        end: &quick_xml::events::BytesEnd<'_>,
        reader: &NsReader<&[u8]>,
    ) -> Result<()> {
        self.xml_depth = self.xml_depth.saturating_sub(1);
        if !self.in_description {
            return Ok(());
        }
        let local = end.local_name();
        let is_rdf_desc = is_rdf_qualified(reader, end.name(), local.as_ref(), "Description");

        if is_rdf_desc {
            if self.owned_depth > 0 {
                self.owned_depth -= 1;
                self.ns_stack.pop_frame();
                return Ok(());
            }
            let mut out = self
                .current_out
                .take()
                .ok_or_else(|| xmp_internal_error("writer missing"))?;
            out.extend_from_slice(b"</rdf:Description>");
            let xml = out;
            if self.description_has_unrelated {
                self.descriptions.push(PreservedDescription {
                    xml,
                    has_unrelated: true,
                });
            }
            self.in_description = false;
            self.description_has_unrelated = false;
            self.owned_depth = 0;
            self.ns_stack.pop_frame();
        } else if self.owned_depth > 0 {
            self.owned_depth -= 1;
            self.ns_stack.pop_frame();
        } else {
            let out = self
                .current_out
                .as_mut()
                .ok_or_else(|| xmp_internal_error("writer missing"))?;
            out.push(b'<');
            out.push(b'/');
            out.extend_from_slice(end.name().as_ref());
            out.push(b'>');
            self.ns_stack.pop_frame();
        }
        Ok(())
    }

    fn handle_comment(&mut self, comment: &quick_xml::events::BytesText<'_>) -> Result<()> {
        if self.in_description && self.owned_depth == 0 {
            let out = self
                .current_out
                .as_mut()
                .ok_or_else(|| xmp_internal_error("writer missing"))?;
            out.extend_from_slice(b"<!--");
            out.extend_from_slice(comment.as_ref());
            out.extend_from_slice(b"-->");
        }
        Ok(())
    }

    fn handle_cdata(&mut self, cdata: &quick_xml::events::BytesCData<'_>) -> Result<()> {
        if self.in_description && self.owned_depth == 0 {
            self.description_has_unrelated = true;
            let out = self
                .current_out
                .as_mut()
                .ok_or_else(|| xmp_internal_error("writer missing"))?;
            out.extend_from_slice(b"<![CDATA[");
            out.extend_from_slice(cdata.as_ref());
            out.extend_from_slice(b"]]>");
        }
        Ok(())
    }

    fn handle_pi(&mut self, pi: &quick_xml::events::BytesPI<'_>) -> Result<()> {
        if self.in_description && self.owned_depth == 0 {
            let out = self
                .current_out
                .as_mut()
                .ok_or_else(|| xmp_internal_error("writer missing"))?;
            out.push(b'<');
            out.push(b'?');
            out.extend_from_slice(pi.as_ref());
            out.extend_from_slice(b"?>");
        }
        Ok(())
    }

    fn handle_general_ref(&mut self, reference: &quick_xml::events::BytesRef<'_>) -> Result<()> {
        let mut value = Vec::new();
        append_xml_reference(reference, &mut value)?;
        if self.in_description && self.owned_depth == 0 {
            self.description_has_unrelated = true;
            let out = self
                .current_out
                .as_mut()
                .ok_or_else(|| xmp_internal_error("writer missing"))?;
            out.extend_from_slice(&value);
        }
        Ok(())
    }
}

pub(crate) fn filter_xmp_packet_with_limits(
    packet: &[u8],
    limits: &crate::resource_limits::ResourceLimits,
) -> Result<Vec<PreservedDescription>> {
    limits.check_metadata_size("XMP packet", packet.len(), limits.max_xmp_bytes())?;
    let packet_str = std::str::from_utf8(packet)
        .map_err(|e| Error::Metadata(format!("XMP packet is not valid UTF-8: {}", e)))?;

    let mut reader = NsReader::from_str(packet_str);
    reader.config_mut().expand_empty_elements = false;
    reader.config_mut().check_end_names = true;
    // Comments are copied verbatim, so one carrying `--` would produce unparseable XML.
    reader.config_mut().check_comments = true;

    let mut buf = Vec::new();
    let mut state = FilterState::new();

    loop {
        let event = reader.read_event_into(&mut buf).map_err(xmp_xml_error)?;
        match event {
            Event::Decl(_) => state.handle_decl()?,
            Event::DocType(_) => {}
            Event::Start(start) => state.handle_start(&start, &reader, limits)?,
            Event::Empty(empty) => state.handle_empty(&empty, &reader, limits)?,
            Event::Text(text) => state.handle_text(&text)?,
            Event::End(end) => state.handle_end(&end, &reader)?,
            Event::Eof => break,
            Event::Comment(comment) => state.handle_comment(&comment)?,
            Event::CData(cdata) => state.handle_cdata(&cdata)?,
            Event::PI(pi) => state.handle_pi(&pi)?,
            Event::GeneralRef(reference) => state.handle_general_ref(&reference)?,
        }
        buf.clear();
    }

    if state.in_description {
        return Err(Error::Metadata(
            "Truncated XMP packet: rdf:Description was not closed".to_string(),
        ));
    }

    Ok(state.descriptions)
}

/// Insert preserved descriptions before the canonical packet's `</rdf:RDF>` end event.
pub(crate) fn merge_preserved_descriptions(
    canonical_new_packet: &[u8],
    preserved: &[PreservedDescription],
) -> Result<Vec<u8>> {
    let packet_str = std::str::from_utf8(canonical_new_packet)
        .map_err(|e| Error::Metadata(format!("Canonical XMP packet is not valid UTF-8: {}", e)))?;

    let mut reader = NsReader::from_str(packet_str);
    reader.config_mut().expand_empty_elements = false;
    reader.config_mut().check_end_names = true;
    // Comments in the canonical packet are copied through, so the same `--` rule applies.
    reader.config_mut().check_comments = true;

    let mut buf = Vec::new();
    let mut output = Vec::new();
    let mut rdf_depth: usize = 0;
    let mut rdf_open_seen = false;
    let mut inserted = false;

    fn write_attr_value(value: &[u8], out: &mut Vec<u8>) {
        for &b in value {
            match b {
                b'&' => out.extend_from_slice(b"&amp;"),
                b'<' => out.extend_from_slice(b"&lt;"),
                b'>' => out.extend_from_slice(b"&gt;"),
                b'"' => out.extend_from_slice(b"&quot;"),
                _ => out.push(b),
            }
        }
    }

    fn write_escaped_text(value: &[u8], out: &mut Vec<u8>) {
        for &b in value {
            match b {
                b'&' => out.extend_from_slice(b"&amp;"),
                b'<' => out.extend_from_slice(b"&lt;"),
                b'>' => out.extend_from_slice(b"&gt;"),
                _ => out.push(b),
            }
        }
    }

    loop {
        let event = reader.read_event_into(&mut buf).map_err(xmp_xml_error)?;

        match event {
            Event::Eof => break,
            Event::Decl(decl) => {
                let bytes = decl.as_ref();
                output.extend_from_slice(b"<?");
                output.extend_from_slice(bytes);
                output.extend_from_slice(b"?>");
            }
            Event::Comment(c) => {
                output.extend_from_slice(b"<!--");
                output.extend_from_slice(c.as_ref());
                output.extend_from_slice(b"-->");
            }
            Event::PI(pi) => {
                output.push(b'<');
                output.push(b'?');
                output.extend_from_slice(pi.as_ref());
                output.extend_from_slice(b"?>");
            }
            Event::Start(start) => {
                let (resolve, _) = reader.resolver().resolve_element(start.name());
                let local = start.local_name();
                let ns_uri = if let ResolveResult::Bound(ns) = resolve {
                    Some(ns.as_ref().to_vec())
                } else {
                    None
                };
                let is_rdf = local_name_eq(local.as_ref(), "RDF")
                    && ns_uri
                        .as_deref()
                        .map(|u| u == RDF_NAMESPACE.as_bytes())
                        .unwrap_or(false);

                output.push(b'<');
                output.extend_from_slice(start.name().as_ref());
                for attr_res in start.attributes() {
                    let attr = attr_res.map_err(xmp_attr_error)?;
                    output.push(b' ');
                    output.extend_from_slice(attr.key.as_ref());
                    output.extend_from_slice(b"=\"");
                    let value = attr_raw_value(&attr, &reader)?;
                    write_attr_value(&value, &mut output);
                    output.push(b'"');
                }
                output.push(b'>');

                if is_rdf {
                    rdf_open_seen = true;
                    rdf_depth += 1;
                }
            }
            Event::Empty(empty) => {
                output.push(b'<');
                output.extend_from_slice(empty.name().as_ref());
                for attr_res in empty.attributes() {
                    let attr = attr_res.map_err(xmp_attr_error)?;
                    output.push(b' ');
                    output.extend_from_slice(attr.key.as_ref());
                    output.extend_from_slice(b"=\"");
                    let value = attr_raw_value(&attr, &reader)?;
                    write_attr_value(&value, &mut output);
                    output.push(b'"');
                }
                output.extend_from_slice(b"/>");
            }
            Event::Text(text) => {
                let bytes: &[u8] = text.as_ref();
                write_escaped_text(bytes, &mut output);
            }
            Event::CData(cdata) => {
                output.extend_from_slice(b"<![CDATA[");
                output.extend_from_slice(cdata.as_ref());
                output.extend_from_slice(b"]]>");
            }
            Event::End(end) => {
                let (resolve, _) = reader.resolver().resolve_element(end.name());
                let local = end.local_name();
                let ns_uri = if let ResolveResult::Bound(ns) = resolve {
                    Some(ns.as_ref().to_vec())
                } else {
                    None
                };
                let is_rdf = local_name_eq(local.as_ref(), "RDF")
                    && ns_uri
                        .as_deref()
                        .map(|u| u == RDF_NAMESPACE.as_bytes())
                        .unwrap_or(false);

                if is_rdf && !inserted {
                    for desc in preserved {
                        output.extend_from_slice(&desc.xml);
                    }
                    inserted = true;
                }
                output.push(b'<');
                output.push(b'/');
                output.extend_from_slice(end.name().as_ref());
                output.push(b'>');

                if is_rdf {
                    rdf_depth -= 1;
                }
            }
            Event::GeneralRef(reference) => {
                append_xml_reference(&reference, &mut output)?;
            }
            Event::DocType(doctype) => {
                output.extend_from_slice(b"<!DOCTYPE ");
                output.extend_from_slice(doctype.as_ref());
                output.push(b'>');
            }
        }
        buf.clear();
    }

    if !rdf_open_seen {
        return Err(Error::Metadata(
            "Canonical XMP packet missing rdf:RDF container".to_string(),
        ));
    }
    if rdf_depth != 0 {
        return Err(Error::Metadata(
            "Canonical XMP packet RDF container was not closed".to_string(),
        ));
    }
    if !inserted {
        return Err(Error::Metadata(
            "Canonical XMP packet did not contain a closing rdf:RDF".to_string(),
        ));
    }

    Ok(output)
}

/// Deduplicate preserved descriptions by serialized XML, keeping the first occurrence.
pub(crate) fn deduplicate_descriptions(
    descs: &[PreservedDescription],
    canonical: &[PreservedDescription],
) -> Vec<PreservedDescription> {
    let mut seen: std::collections::HashSet<Vec<u8>> = std::collections::HashSet::new();
    for c in canonical {
        seen.insert(c.xml.clone());
    }
    let mut out: Vec<PreservedDescription> = Vec::new();
    for d in descs {
        if seen.insert(d.xml.clone()) {
            out.push(d.clone());
        }
    }
    out
}

fn local_name_eq(a: &[u8], b: &str) -> bool {
    if let Ok(s) = std::str::from_utf8(a) {
        s == b
    } else {
        false
    }
}

fn append_description_open(
    out: &mut Vec<u8>,
    start: &quick_xml::events::BytesStart<'_>,
    ns_stack: &NsStack,
    reader: &NsReader<&[u8]>,
    self_closing: bool,
) -> Result<()> {
    out.push(b'<');
    out.extend_from_slice(b"rdf:Description");

    let mut written: std::collections::BTreeSet<Vec<u8>> = std::collections::BTreeSet::new();

    for attr_res in start.attributes() {
        let attr = attr_res.map_err(xmp_attr_error)?;
        let key = attr.key.as_ref();
        if !is_xmlns_attr(key) && !is_xml_lang_attr(key) && attribute_is_owned(&attr, ns_stack) {
            continue;
        }
        let value = attr_raw_value(&attr, reader)?;
        append_attr(out, key, &value);
        written.insert(key.to_vec());
    }

    let rdf_uri = RDF_NAMESPACE.as_bytes();
    let rdf_attr = b"xmlns:rdf" as &[u8];
    let has_rdf_decl = written.contains(rdf_attr);
    if !has_rdf_decl {
        let already = start.attributes().any(|a| {
            a.as_ref()
                .is_ok_and(|attr| attr.key.as_ref() == rdf_attr && attr.value.as_ref() == rdf_uri)
        });
        if !already {
            append_attr(out, rdf_attr, rdf_uri);
            written.insert(rdf_attr.to_vec());
        }
    }

    let mut inherited: Vec<(Vec<u8>, Vec<u8>)> = ns_stack
        .snapshot()
        .into_iter()
        .filter(|(p, _)| !p.is_empty())
        .collect();
    inherited.sort_by(|a, b| a.0.cmp(&b.0));

    for (prefix, uri) in inherited {
        let mut attr_name = Vec::with_capacity(prefix.len() + 6);
        attr_name.extend_from_slice(b"xmlns:");
        attr_name.extend_from_slice(&prefix);
        if written.contains(&attr_name) {
            continue;
        }
        let already = start.attributes().any(|a| {
            a.as_ref().is_ok_and(|attr| {
                attr.key.as_ref() == attr_name.as_slice() && attr.value.as_ref() == uri.as_slice()
            })
        });
        if already {
            continue;
        }
        append_attr(out, &attr_name, &uri);
        written.insert(attr_name);
    }

    if self_closing {
        out.extend_from_slice(b"/>");
    } else {
        out.push(b'>');
    }
    Ok(())
}

fn append_start(
    out: &mut Vec<u8>,
    start: &quick_xml::events::BytesStart<'_>,
    ns_stack: &NsStack,
    reader: &NsReader<&[u8]>,
) -> Result<()> {
    out.push(b'<');
    out.extend_from_slice(start.name().as_ref());

    let frame_prefixes: std::collections::HashSet<Vec<u8>> = ns_stack
        .frames
        .last()
        .map(|f| f.iter().map(|(p, _)| p.clone()).collect())
        .unwrap_or_default();

    for attr_res in start.attributes() {
        let attr = attr_res.map_err(xmp_attr_error)?;
        let key = attr.key.as_ref();
        if is_xmlns_attr(key) || is_xml_lang_attr(key) {
            let value = attr_raw_value(&attr, reader)?;
            append_attr(out, key, &value);
            continue;
        }
        if attribute_is_owned(&attr, ns_stack) {
            continue;
        }
        let value = attr_raw_value(&attr, reader)?;
        append_attr(out, key, &value);
    }

    for (prefix, uri) in ns_stack.snapshot() {
        if prefix.is_empty() {
            continue;
        }
        if !frame_prefixes.contains(&prefix) {
            continue;
        }
        let mut attr_name = Vec::with_capacity(prefix.len() + 6);
        attr_name.extend_from_slice(b"xmlns:");
        attr_name.extend_from_slice(&prefix);
        let already = start.attributes().any(|a| {
            a.as_ref()
                .is_ok_and(|attr| attr.key.as_ref() == attr_name.as_slice())
        });
        if already {
            continue;
        }
        append_attr(out, &attr_name, &uri);
    }

    out.push(b'>');
    Ok(())
}

fn append_empty(
    out: &mut Vec<u8>,
    empty: &quick_xml::events::BytesStart<'_>,
    ns_stack: &NsStack,
    reader: &NsReader<&[u8]>,
) -> Result<()> {
    out.push(b'<');
    out.extend_from_slice(empty.name().as_ref());

    let frame_prefixes: std::collections::HashSet<Vec<u8>> = ns_stack
        .frames
        .last()
        .map(|f| f.iter().map(|(p, _)| p.clone()).collect())
        .unwrap_or_default();

    for attr_res in empty.attributes() {
        let attr = attr_res.map_err(xmp_attr_error)?;
        let key = attr.key.as_ref();
        if is_xmlns_attr(key) || is_xml_lang_attr(key) {
            let value = attr_raw_value(&attr, reader)?;
            append_attr(out, key, &value);
            continue;
        }
        if attribute_is_owned(&attr, ns_stack) {
            continue;
        }
        let value = attr_raw_value(&attr, reader)?;
        append_attr(out, key, &value);
    }

    for (prefix, uri) in ns_stack.snapshot() {
        if prefix.is_empty() {
            continue;
        }
        if !frame_prefixes.contains(&prefix) {
            continue;
        }
        let mut attr_name = Vec::with_capacity(prefix.len() + 6);
        attr_name.extend_from_slice(b"xmlns:");
        attr_name.extend_from_slice(&prefix);
        let already = empty.attributes().any(|a| {
            a.as_ref()
                .is_ok_and(|attr| attr.key.as_ref() == attr_name.as_slice())
        });
        if already {
            continue;
        }
        append_attr(out, &attr_name, &uri);
    }

    out.extend_from_slice(b"/>");
    Ok(())
}

/// Extracted XMP fields and data-mining properties.
#[derive(Debug, Default)]
pub(crate) struct ExtractedXmp {
    pub(crate) dc_rights: Option<String>,
    pub(crate) dc_creator: Option<String>,
    pub(crate) xmp_rights_web_statement: Option<String>,
    pub(crate) xmp_rights_usage_terms: Option<String>,
    pub(crate) ai_constraints: Option<String>,
    pub(crate) photoshop_credit: Option<String>,
    pub(crate) copyright_owner: Option<String>,
    pub(crate) licensor_name: Option<String>,
    pub(crate) licensor_email: Option<String>,
    pub(crate) licensor_url: Option<String>,
    pub(crate) xmp_metadata_date: Option<String>,
    pub(crate) notice_applied_at: Option<String>,
    pub(crate) protection_seed: Option<String>,
    pub(crate) plus_data_mining_attr: Option<String>,
    pub(crate) plus_data_mining_element: Option<String>,
    pub(crate) iptc_data_mining_attribute: Option<String>,
    pub(crate) iptc_dmi_prohibited: Option<String>,
    pub(crate) iptc_dmi_allowed: Option<String>,
    pub(crate) iptc_dmi: Option<String>,
    pub(crate) tdm_reserve_tdm: Option<String>,
    pub(crate) depth_exceeded: bool,
}

#[derive(Clone, Copy)]
enum ElementField {
    DcRights,
    DcCreator,
    XmpRightsWebStatement,
    XmpRightsUsageTerms,
    AiConstraints,
    PhotoshopCredit,
    CopyrightOwner,
    LicensorName,
    LicensorEmail,
    LicensorUrl,
    XmpMetadataDate,
    NoticeAppliedAt,
    PlusDataMining,
}

impl ElementField {
    fn bit(self) -> u32 {
        1u32 << (self as u32)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ElementKind {
    Text,
    Alt,
    Seq,
}

#[derive(Clone, Copy)]
enum AttributeField {
    ProtectionSeed,
    PlusDataMining,
    IptcDataMiningAttribute,
    IptcDmiProhibited,
    IptcDmiAllowed,
    IptcDmi,
    TdmReserveTdm,
}

const ATTRIBUTE_FIELDS: [AttributeField; 7] = [
    AttributeField::ProtectionSeed,
    AttributeField::PlusDataMining,
    AttributeField::IptcDataMiningAttribute,
    AttributeField::IptcDmiProhibited,
    AttributeField::IptcDmiAllowed,
    AttributeField::IptcDmi,
    AttributeField::TdmReserveTdm,
];

struct TextCapture {
    field: ElementField,
    depth: usize,
    qname: Vec<u8>,
    buffer: String,
}

struct LiCapture {
    depth: usize,
    qname: Vec<u8>,
    buffer: String,
}

struct ContainerCapture {
    field: ElementField,
    kind: ElementKind,
    depth: usize,
    qname: Vec<u8>,
    result: Option<String>,
    li_done: bool,
    li_active: Option<LiCapture>,
}

enum ActiveCapture {
    Text(TextCapture),
    Container(ContainerCapture),
}

/// Extract XMP fields and data-mining properties with namespace-aware parsing.
pub(crate) fn extract_xmp_properties(xmp_str: &str, max_depth: Option<usize>) -> ExtractedXmp {
    if let Some(limit) = max_depth {
        if !xmp_depth_within_limit(xmp_str, limit) {
            return ExtractedXmp {
                depth_exceeded: true,
                ..ExtractedXmp::default()
            };
        }
    }

    let Some(normalized) = normalize_xmp_input(xmp_str) else {
        return ExtractedXmp::default();
    };

    let mut reader = NsReader::from_str(&normalized);
    reader.config_mut().expand_empty_elements = false;
    reader.config_mut().check_end_names = false;
    reader.config_mut().allow_unmatched_ends = true;
    reader.config_mut().allow_dangling_amp = true;

    let mut out = ExtractedXmp::default();
    let mut buf = Vec::new();
    let mut depth: usize = 0;
    let mut elem_seen: u32 = 0;
    let mut active: Option<ActiveCapture> = None;

    loop {
        let event = match reader.read_event_into(&mut buf) {
            Ok(event) => event,
            Err(_) => {
                scan_attributes_in_raw(normalized.as_bytes(), &reader, &mut out);
                break;
            }
        };

        match event {
            Event::Start(start) => {
                collect_attributes(&start, &reader, &mut out);
                let element_depth = depth;
                let ns = resolve_namespace(&reader.resolver().resolve_element(start.name()).0);
                let local = start.local_name();
                let local_bytes = local.as_ref();
                let name = start.name();
                let qname = name.as_ref();
                let is_li = ns == Some(RDF_NAMESPACE) && local_bytes == b"li";

                if let Some(ActiveCapture::Container(container)) = active.as_mut() {
                    if is_li
                        && element_depth > container.depth
                        && !container.li_done
                        && container.li_active.is_none()
                    {
                        container.li_active = Some(LiCapture {
                            depth: element_depth,
                            qname: qname.to_vec(),
                            buffer: String::new(),
                        });
                    }
                }
                if active.is_none() {
                    if let Some((field, kind)) = element_field_for(ns, local_bytes) {
                        let bit = field.bit();
                        if elem_seen & bit == 0 {
                            elem_seen |= bit;
                            active = Some(match kind {
                                ElementKind::Text => ActiveCapture::Text(TextCapture {
                                    field,
                                    depth: element_depth,
                                    qname: qname.to_vec(),
                                    buffer: String::new(),
                                }),
                                ElementKind::Alt | ElementKind::Seq => {
                                    ActiveCapture::Container(ContainerCapture {
                                        field,
                                        kind,
                                        depth: element_depth,
                                        qname: qname.to_vec(),
                                        result: None,
                                        li_done: false,
                                        li_active: None,
                                    })
                                }
                            });
                        }
                    }
                }
                depth += 1;
            }
            Event::Empty(empty) => {
                collect_attributes(&empty, &reader, &mut out);
                let element_depth = depth;
                let ns = resolve_namespace(&reader.resolver().resolve_element(empty.name()).0);
                let local = empty.local_name();
                let local_bytes = local.as_ref();
                let is_li = ns == Some(RDF_NAMESPACE) && local_bytes == b"li";

                if let Some(ActiveCapture::Container(container)) = active.as_mut() {
                    if is_li
                        && element_depth > container.depth
                        && !container.li_done
                        && container.li_active.is_none()
                        && container.kind == ElementKind::Alt
                    {
                        container.li_done = true;
                    }
                }
                if active.is_none() {
                    if let Some((field, _)) = element_field_for(ns, local_bytes) {
                        elem_seen |= field.bit();
                    }
                }
            }
            Event::Text(text) => {
                let bytes: &[u8] = text.as_ref();
                append_bytes_to_active(&mut active, bytes);
            }
            Event::CData(cdata) => {
                append_bytes_to_active(&mut active, cdata.as_ref());
            }
            Event::GeneralRef(reference) => {
                let decoded = decode_general_reference(&reference);
                append_str_to_active(&mut active, &decoded);
            }
            Event::End(end) => {
                depth = depth.saturating_sub(1);
                let end_name = end.name();
                let end_bytes = end_name.as_ref();
                if let Some(capture) = active.take() {
                    match capture {
                        ActiveCapture::Text(text) => {
                            if depth == text.depth && end_bytes == text.qname.as_slice() {
                                if !text.buffer.is_empty() {
                                    set_element_field(&mut out, text.field, text.buffer);
                                }
                            } else if depth >= text.depth {
                                active = Some(ActiveCapture::Text(text));
                            }
                        }
                        ActiveCapture::Container(mut container) => {
                            if depth < container.depth {
                                // An enclosing element ended early; discard the partial container.
                            } else if depth == container.depth {
                                if end_bytes == container.qname.as_slice() {
                                    if let Some(value) = container.result.take() {
                                        if !value.is_empty() {
                                            set_element_field(&mut out, container.field, value);
                                        }
                                    }
                                } else {
                                    active = Some(ActiveCapture::Container(container));
                                }
                            } else {
                                if let Some(li) = container.li_active.take() {
                                    if depth < li.depth {
                                        if container.kind == ElementKind::Alt {
                                            container.li_done = true;
                                        }
                                    } else if depth == li.depth {
                                        if end_bytes == li.qname.as_slice() && !li.buffer.is_empty()
                                        {
                                            container.result = Some(li.buffer);
                                            container.li_done = true;
                                        } else if container.kind == ElementKind::Alt {
                                            container.li_done = true;
                                        }
                                    } else {
                                        container.li_active = Some(li);
                                    }
                                }
                                active = Some(ActiveCapture::Container(container));
                            }
                        }
                    }
                }
            }
            Event::Decl(_) | Event::Comment(_) | Event::PI(_) | Event::DocType(_) => {}
            Event::Eof => break,
        }
        buf.clear();
    }

    out
}

/// Return whether XMP tag nesting stays within `max_depth`.
pub(crate) fn xmp_depth_within_limit(xmp_str: &str, max_depth: usize) -> bool {
    let mut depth: usize = 0;
    let bytes = xmp_str.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            if xmp_str[i..].starts_with("<!--") {
                match xmp_str[i..].find("-->") {
                    Some(rel) => {
                        i += rel + 3;
                        continue;
                    }
                    None => break,
                }
            }
            if xmp_str[i..].starts_with("<?") {
                match xmp_str[i..].find("?>") {
                    Some(rel) => {
                        i += rel + 2;
                        continue;
                    }
                    None => break,
                }
            }
            if xmp_str[i..].starts_with("<!") {
                match xmp_str[i + 1..].find('>') {
                    Some(rel) => {
                        i += rel + 2;
                        continue;
                    }
                    None => break,
                }
            }
            if i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                depth = depth.saturating_sub(1);
                i += 2;
                while i < bytes.len() && bytes[i] != b'>' {
                    i += 1;
                }
            } else {
                let tag_start = i + 1;
                let mut tag_end = tag_start;
                while tag_end < bytes.len() && bytes[tag_end] != b'>' {
                    tag_end += 1;
                }
                if tag_end < bytes.len() {
                    let tag_content = &xmp_str[tag_start..tag_end];
                    let trimmed = tag_content.trim_end();
                    let is_self_closing =
                        trimmed.ends_with('/') || tag_content.bytes().last() == Some(b'/');
                    if !is_self_closing {
                        depth += 1;
                        if depth > max_depth {
                            return false;
                        }
                    }
                }
                i = tag_end + 1;
            }
        } else {
            i += 1;
        }
    }
    true
}

fn normalize_xmp_input(xmp_str: &str) -> Option<String> {
    let trimmed =
        xmp_str.trim_start_matches(|c: char| matches!(c, '\u{feff}' | '\0') || c.is_whitespace());
    let after_header = match trimmed.strip_prefix(XMP_NAMESPACE) {
        Some(rest) => rest.strip_prefix('\0').unwrap_or(rest),
        None => trimmed,
    };
    let input =
        after_header.trim_matches(|c: char| matches!(c, '\u{feff}' | '\0') || c.is_whitespace());
    if input.is_empty() {
        return None;
    }
    if let Some(lt) = input.find('<') {
        let prefix = input[..lt].trim();
        if prefix.is_empty() {
            Some(input.to_string())
        } else if prefix.contains('=')
            && (prefix.starts_with("xmlns:") || prefix.starts_with("xmlns="))
        {
            let mut wrapped = String::with_capacity(input.len() + 24);
            wrapped.push_str("<xmp-scan ");
            wrapped.push_str(prefix);
            wrapped.push('>');
            wrapped.push_str(&input[lt..]);
            wrapped.push_str("</xmp-scan>");
            Some(wrapped)
        } else {
            Some(input[lt..].to_string())
        }
    } else {
        let mut wrapped = String::with_capacity(input.len() + 16);
        wrapped.push_str("<xmp-scan ");
        wrapped.push_str(input);
        wrapped.push_str("/>");
        Some(wrapped)
    }
}

fn resolve_namespace(resolve: &ResolveResult<'_>) -> Option<&'static str> {
    match resolve {
        ResolveResult::Bound(ns) => {
            let uri = std::str::from_utf8(ns.as_ref()).ok()?;
            if uri == DC_NAMESPACE {
                Some(DC_NAMESPACE)
            } else if uri == XMP_RIGHTS_NAMESPACE {
                Some(XMP_RIGHTS_NAMESPACE)
            } else if uri == XMP_NAMESPACE {
                Some(XMP_NAMESPACE)
            } else if uri == PHOTOSHOP_NAMESPACE {
                Some(PHOTOSHOP_NAMESPACE)
            } else if uri == IPTC_EXT_NAMESPACE {
                Some(IPTC_EXT_NAMESPACE)
            } else if uri == PLUS_NAMESPACE {
                Some(PLUS_NAMESPACE)
            } else if uri == STEGOEGGO_NAMESPACE {
                Some(STEGOEGGO_NAMESPACE)
            } else if uri == RDF_NAMESPACE {
                Some(RDF_NAMESPACE)
            } else {
                None
            }
        }
        ResolveResult::Unknown(prefix) => fallback_namespace_for_prefix(prefix.as_ref()),
        _ => None,
    }
}

fn fallback_namespace_for_prefix(prefix: &[u8]) -> Option<&'static str> {
    if prefix == b"plus" {
        Some(PLUS_NAMESPACE)
    } else if prefix == b"stegoeggo" {
        Some(STEGOEGGO_NAMESPACE)
    } else if prefix == b"rdf" {
        Some(RDF_NAMESPACE)
    } else if prefix == b"dc" {
        Some(DC_NAMESPACE)
    } else if prefix == b"xmpRights" {
        Some(XMP_RIGHTS_NAMESPACE)
    } else if prefix == b"xmp" {
        Some(XMP_NAMESPACE)
    } else if prefix == b"photoshop" {
        Some(PHOTOSHOP_NAMESPACE)
    } else if prefix == b"Iptc4xmpExt" {
        Some(IPTC_EXT_NAMESPACE)
    } else {
        None
    }
}

fn element_field_for(
    namespace: Option<&'static str>,
    local: &[u8],
) -> Option<(ElementField, ElementKind)> {
    if namespace == Some(DC_NAMESPACE) && local == b"rights" {
        return Some((ElementField::DcRights, ElementKind::Alt));
    }
    if namespace == Some(DC_NAMESPACE) && local == b"creator" {
        return Some((ElementField::DcCreator, ElementKind::Seq));
    }
    if namespace == Some(XMP_RIGHTS_NAMESPACE) && local == b"WebStatement" {
        return Some((ElementField::XmpRightsWebStatement, ElementKind::Text));
    }
    if namespace == Some(XMP_RIGHTS_NAMESPACE) && local == b"UsageTerms" {
        return Some((ElementField::XmpRightsUsageTerms, ElementKind::Alt));
    }
    if namespace == Some(STEGOEGGO_NAMESPACE) && local == b"AIConstraints" {
        return Some((ElementField::AiConstraints, ElementKind::Text));
    }
    if namespace == Some(STEGOEGGO_NAMESPACE) && local == b"CopyrightOwner" {
        return Some((ElementField::CopyrightOwner, ElementKind::Text));
    }
    if namespace == Some(STEGOEGGO_NAMESPACE) && local == b"LicensorName" {
        return Some((ElementField::LicensorName, ElementKind::Text));
    }
    if namespace == Some(STEGOEGGO_NAMESPACE) && local == b"LicensorEmail" {
        return Some((ElementField::LicensorEmail, ElementKind::Text));
    }
    if namespace == Some(STEGOEGGO_NAMESPACE) && local == b"LicensorURL" {
        return Some((ElementField::LicensorUrl, ElementKind::Text));
    }
    if namespace == Some(STEGOEGGO_NAMESPACE) && local == b"NoticeAppliedAt" {
        return Some((ElementField::NoticeAppliedAt, ElementKind::Text));
    }
    if namespace == Some(PHOTOSHOP_NAMESPACE) && local == b"Credit" {
        return Some((ElementField::PhotoshopCredit, ElementKind::Text));
    }
    if namespace == Some(XMP_NAMESPACE) && local == b"MetadataDate" {
        return Some((ElementField::XmpMetadataDate, ElementKind::Text));
    }
    if namespace == Some(PLUS_NAMESPACE) && local == b"DataMining" {
        return Some((ElementField::PlusDataMining, ElementKind::Text));
    }
    None
}

fn attribute_field_for(resolve: &ResolveResult<'_>, key: &[u8]) -> Option<AttributeField> {
    let prefix = extract_prefix(key);
    let local = extract_local(key);
    // TDMRep has no settled XMP namespace and legacy files bind `tdm` to unrelated URIs.
    if prefix == b"tdm" && local == b"reserve_tdm" {
        return Some(AttributeField::TdmReserveTdm);
    }
    let namespace = resolve_namespace(resolve)?;
    if namespace == STEGOEGGO_NAMESPACE && local == b"ProtectionSeed" {
        return Some(AttributeField::ProtectionSeed);
    }
    if namespace == PLUS_NAMESPACE && local == b"DataMining" {
        return Some(AttributeField::PlusDataMining);
    }
    if namespace == IPTC_EXT_NAMESPACE && local == b"DataMiningAttribute" {
        return Some(AttributeField::IptcDataMiningAttribute);
    }
    if namespace == IPTC_EXT_NAMESPACE && local == b"DMI-Prohibited" {
        return Some(AttributeField::IptcDmiProhibited);
    }
    if namespace == IPTC_EXT_NAMESPACE && local == b"DMI-Allowed" {
        return Some(AttributeField::IptcDmiAllowed);
    }
    if namespace == IPTC_EXT_NAMESPACE && local == b"DMI" {
        return Some(AttributeField::IptcDmi);
    }
    None
}

fn collect_attributes(
    start: &quick_xml::events::BytesStart<'_>,
    reader: &NsReader<&[u8]>,
    out: &mut ExtractedXmp,
) {
    let mut parsed: Vec<(AttributeField, String)> = Vec::new();
    let mut failed = false;
    let mut attrs = start.attributes();
    let _ = attrs.with_checks(false);
    for attr_res in attrs {
        let attr = match attr_res {
            Ok(attr) => attr,
            Err(_) => {
                failed = true;
                break;
            }
        };
        let key = attr.key.as_ref();
        let (resolve, _) = reader.resolver().resolve_attribute(attr.key);
        let Some(field) = attribute_field_for(&resolve, key) else {
            continue;
        };
        let value = match attr
            .decoded_and_normalized_value(quick_xml::XmlVersion::Implicit1_0, reader.decoder())
        {
            Ok(value) => value.into_owned(),
            Err(_) => decode_entities_once(&String::from_utf8_lossy(attr.value.as_ref())),
        };
        parsed.push((field, value));
    }

    if failed {
        scan_attributes_in_raw(start.attributes_raw(), reader, out);
    } else {
        for (field, value) in parsed {
            set_attribute_field(out, field, value);
        }
    }
}

fn append_bytes_to_active(active: &mut Option<ActiveCapture>, bytes: &[u8]) {
    let content = String::from_utf8_lossy(bytes);
    append_str_to_active(active, content.as_ref());
}

fn append_str_to_active(active: &mut Option<ActiveCapture>, content: &str) {
    match active {
        Some(ActiveCapture::Text(text)) => text.buffer.push_str(content),
        Some(ActiveCapture::Container(container)) => {
            if let Some(li) = container.li_active.as_mut() {
                li.buffer.push_str(content);
            }
        }
        None => {}
    }
}

fn decode_general_reference(reference: &quick_xml::events::BytesRef<'_>) -> String {
    let raw = &reference[..];
    let raw_str = String::from_utf8_lossy(raw);
    if let Some(character) = decode_entity_reference(raw_str.as_ref()) {
        return character.to_string();
    }
    let mut literal = String::with_capacity(raw_str.len() + 2);
    literal.push('&');
    literal.push_str(raw_str.as_ref());
    literal.push(';');
    literal
}

fn decode_entities_once(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let Some(semi) = after.find(';') else {
            out.push('&');
            out.push_str(after);
            return out;
        };
        let reference = &after[..semi];
        if let Some(character) = decode_entity_reference(reference) {
            out.push(character);
        } else {
            out.push('&');
            out.push_str(reference);
            out.push(';');
        }
        rest = &after[semi + 1..];
    }
    out.push_str(rest);
    out
}

fn decode_entity_reference(reference: &str) -> Option<char> {
    if let Some(rest) = reference.strip_prefix("#x") {
        if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let code = u32::from_str_radix(rest, 16).ok()?;
        let character = char::from_u32(code)?;
        return is_xml10_char(character).then_some(character);
    }
    if let Some(rest) = reference.strip_prefix('#') {
        if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let code = rest.parse::<u32>().ok()?;
        let character = char::from_u32(code)?;
        return is_xml10_char(character).then_some(character);
    }
    match reference {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "apos" => Some('\''),
        "quot" => Some('"'),
        _ => None,
    }
}

fn is_xml10_char(character: char) -> bool {
    matches!(character, '\u{9}' | '\u{a}' | '\u{d}')
        || ('\u{20}'..='\u{d7ff}').contains(&character)
        || ('\u{e000}'..='\u{fffd}').contains(&character)
        || ('\u{10000}'..='\u{10ffff}').contains(&character)
}

fn set_element_field(out: &mut ExtractedXmp, field: ElementField, value: String) {
    match field {
        ElementField::DcRights => out.dc_rights = Some(value),
        ElementField::DcCreator => out.dc_creator = Some(value),
        ElementField::XmpRightsWebStatement => out.xmp_rights_web_statement = Some(value),
        ElementField::XmpRightsUsageTerms => out.xmp_rights_usage_terms = Some(value),
        ElementField::AiConstraints => out.ai_constraints = Some(value),
        ElementField::PhotoshopCredit => out.photoshop_credit = Some(value),
        ElementField::CopyrightOwner => out.copyright_owner = Some(value),
        ElementField::LicensorName => out.licensor_name = Some(value),
        ElementField::LicensorEmail => out.licensor_email = Some(value),
        ElementField::LicensorUrl => out.licensor_url = Some(value),
        ElementField::XmpMetadataDate => out.xmp_metadata_date = Some(value),
        ElementField::NoticeAppliedAt => out.notice_applied_at = Some(value),
        ElementField::PlusDataMining => out.plus_data_mining_element = Some(value),
    }
}

fn has_attribute_field(out: &ExtractedXmp, field: AttributeField) -> bool {
    match field {
        AttributeField::ProtectionSeed => out.protection_seed.is_some(),
        AttributeField::PlusDataMining => out.plus_data_mining_attr.is_some(),
        AttributeField::IptcDataMiningAttribute => out.iptc_data_mining_attribute.is_some(),
        AttributeField::IptcDmiProhibited => out.iptc_dmi_prohibited.is_some(),
        AttributeField::IptcDmiAllowed => out.iptc_dmi_allowed.is_some(),
        AttributeField::IptcDmi => out.iptc_dmi.is_some(),
        AttributeField::TdmReserveTdm => out.tdm_reserve_tdm.is_some(),
    }
}

fn set_attribute_field(out: &mut ExtractedXmp, field: AttributeField, value: String) {
    let slot = match field {
        AttributeField::ProtectionSeed => &mut out.protection_seed,
        AttributeField::PlusDataMining => &mut out.plus_data_mining_attr,
        AttributeField::IptcDataMiningAttribute => &mut out.iptc_data_mining_attribute,
        AttributeField::IptcDmiProhibited => &mut out.iptc_dmi_prohibited,
        AttributeField::IptcDmiAllowed => &mut out.iptc_dmi_allowed,
        AttributeField::IptcDmi => &mut out.iptc_dmi,
        AttributeField::TdmReserveTdm => &mut out.tdm_reserve_tdm,
    };
    if slot.is_none() {
        *slot = Some(value);
    }
}

fn scan_attributes_in_raw(raw: &[u8], reader: &NsReader<&[u8]>, out: &mut ExtractedXmp) {
    let bindings = capture_resolver_bindings(reader);
    for field in ATTRIBUTE_FIELDS {
        if has_attribute_field(out, field) {
            continue;
        }
        let names = attribute_candidate_names(field, &bindings);
        let mut best: Option<(usize, Vec<u8>)> = None;
        for name in names {
            if let Some((position, value)) = scan_raw_attribute_at(raw, &name) {
                let replace = match &best {
                    Some((best_position, _)) => position < *best_position,
                    None => true,
                };
                if replace {
                    best = Some((position, value));
                }
            }
        }
        if let Some((_, value)) = best {
            let decoded = decode_entities_once(&String::from_utf8_lossy(&value));
            set_attribute_field(out, field, decoded);
        }
    }
}

fn attribute_candidate_names(
    field: AttributeField,
    bindings: &[(Vec<u8>, Vec<u8>)],
) -> Vec<Vec<u8>> {
    let (namespace, local): (Option<&str>, &[u8]) = match field {
        AttributeField::ProtectionSeed => (Some(STEGOEGGO_NAMESPACE), b"ProtectionSeed" as &[u8]),
        AttributeField::PlusDataMining => (Some(PLUS_NAMESPACE), b"DataMining" as &[u8]),
        AttributeField::IptcDataMiningAttribute => {
            (Some(IPTC_EXT_NAMESPACE), b"DataMiningAttribute" as &[u8])
        }
        AttributeField::IptcDmiProhibited => (Some(IPTC_EXT_NAMESPACE), b"DMI-Prohibited" as &[u8]),
        AttributeField::IptcDmiAllowed => (Some(IPTC_EXT_NAMESPACE), b"DMI-Allowed" as &[u8]),
        AttributeField::IptcDmi => (Some(IPTC_EXT_NAMESPACE), b"DMI" as &[u8]),
        AttributeField::TdmReserveTdm => (None, b"reserve_tdm" as &[u8]),
    };
    let prefix: &[u8] = match field {
        AttributeField::ProtectionSeed => b"stegoeggo:",
        AttributeField::PlusDataMining => b"plus:",
        AttributeField::IptcDataMiningAttribute
        | AttributeField::IptcDmiProhibited
        | AttributeField::IptcDmiAllowed
        | AttributeField::IptcDmi => b"Iptc4xmpExt:",
        AttributeField::TdmReserveTdm => b"tdm:",
    };
    let mut names = Vec::new();
    let mut canonical = prefix.to_vec();
    canonical.extend_from_slice(local);
    names.push(canonical);
    if let Some(namespace) = namespace {
        for (bound_prefix, uri) in bindings {
            if bound_prefix.is_empty() || uri.as_slice() != namespace.as_bytes() {
                continue;
            }
            let mut name = bound_prefix.clone();
            name.push(b':');
            name.extend_from_slice(local);
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

fn scan_raw_attribute_at(raw: &[u8], name: &[u8]) -> Option<(usize, Vec<u8>)> {
    let mut pattern = Vec::with_capacity(name.len() + 2);
    pattern.extend_from_slice(name);
    pattern.extend_from_slice(b"=\"");
    let start = find_subslice(raw, &pattern)?;
    let value_start = start + pattern.len();
    let mut cursor = value_start;
    loop {
        let end = cursor + find_subslice(&raw[cursor..], b"\"")?;
        let terminator_ok = match std::str::from_utf8(&raw[end + 1..])
            .ok()
            .and_then(|rest| rest.chars().next())
        {
            None => true,
            Some(c) => c.is_whitespace() || c == '/' || c == '>',
        };
        if terminator_ok {
            return Some((start, raw[value_start..end].to_vec()));
        }
        cursor = end + 1;
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACKET_TEMPLATE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
{descriptions}
</rdf:RDF>
</x:xmpmeta>"#;

    fn build_packet(descriptions: &str) -> Vec<u8> {
        PACKET_TEMPLATE
            .replace("{descriptions}", descriptions)
            .into_bytes()
    }

    #[test]
    fn recognizes_rdf_description_with_standard_prefix() {
        let packet = build_packet(r#"<rdf:Description rdf:about=""/>"#);
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert_eq!(result.len(), 1, "one description found");
    }

    #[test]
    fn recognizes_rdf_description_with_alternate_prefix() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<r:Description xmlns:r="http://www.w3.org/1999/02/22-rdf-syntax-ns#" rdf:about=""/>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let _ = filter_xmp_packet(&packet).expect("alternate prefix should parse");
    }

    #[test]
    fn recognizes_namespace_declared_on_outer_xmpmeta() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
            xmlns:dc="http://purl.org/dc/elements/1.1/">
<rdf:RDF>
<rdf:Description rdf:about="">
<dc:creator>OuterNsCreator</dc:creator>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert_eq!(result.len(), 1);
        let xml = std::str::from_utf8(&result[0].xml).expect("utf8");
        assert!(xml.contains("OuterNsCreator"));
        assert!(xml.contains("xmlns:dc"));
    }

    #[test]
    fn recognizes_namespace_declared_on_rdf_element() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
         xmlns:dc="http://purl.org/dc/elements/1.1/">
<rdf:Description rdf:about="">
<dc:creator>RdfNsCreator</dc:creator>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert_eq!(result.len(), 1);
        let xml = std::str::from_utf8(&result[0].xml).expect("utf8");
        assert!(xml.contains("RdfNsCreator"));
        assert!(xml.contains("xmlns:dc"));
    }

    #[test]
    fn sibling_description_does_not_inherit_prefix_from_earlier_description() {
        let packet = build_packet(
            r#"<rdf:Description xmlns:ext="urn:ext:first"><ext:alpha>A</ext:alpha></rdf:Description><rdf:Description><ext:beta>B</ext:beta></rdf:Description>"#,
        );
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert_eq!(result.len(), 2, "both descriptions preserved");
        let second = std::str::from_utf8(&result[1].xml).expect("utf8");
        assert!(
            !second.contains("urn:ext:first"),
            "sibling must not inherit the first description's binding: {second}"
        );
        assert!(
            second.contains("B"),
            "unrelated content must survive: {second}"
        );
    }

    #[test]
    fn sibling_description_redeclared_prefix_still_resolves() {
        let packet = build_packet(
            r#"<rdf:Description xmlns:ext="urn:ext:first"><ext:alpha>A</ext:alpha></rdf:Description><rdf:Description xmlns:ext="urn:ext:second"><ext:beta>B</ext:beta></rdf:Description>"#,
        );
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert_eq!(result.len(), 2, "both descriptions preserved");
        let second = std::str::from_utf8(&result[1].xml).expect("utf8");
        assert!(
            second.contains("xmlns:ext=\"urn:ext:second\""),
            "redeclared binding must win: {second}"
        );
        assert!(
            !second.contains("urn:ext:first"),
            "stale sibling binding must not survive: {second}"
        );
    }

    #[test]
    fn removes_owned_plus_attribute_under_alternate_prefix() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description xmlns:p="http://ns.useplus.org/ldf/xmp/1.0/"
                p:DataMining="http://example.com/v1"/>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert!(
            result.is_empty(),
            "owned-only description should be removed; got: {:?}",
            result
        );
    }

    #[test]
    fn removes_owned_stegoeggo_attribute_under_alternate_prefix() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description xmlns:s="https://github.com/eggstack/stegoeggo"
                s:ProtectionSeed="123"/>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert!(
            result.is_empty(),
            "owned-only description should be removed; got: {:?}",
            result
        );
    }

    #[test]
    fn preserves_same_local_name_under_unrelated_namespace() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description xmlns:other="http://example.com/other/"
                other:DataMining="UnrelatedDataMiningValue"/>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert_eq!(result.len(), 1);
        let xml = std::str::from_utf8(&result[0].xml).expect("utf8");
        assert!(
            xml.contains("UnrelatedDataMiningValue"),
            "unrelated same-local should survive: {}",
            xml
        );
    }

    #[test]
    fn preserves_unprefixed_same_local_name() {
        let packet = build_packet(r#"<rdf:Description DataMining="UnrelatedUnprefixed"/>"#);
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert_eq!(result.len(), 1);
        let xml = std::str::from_utf8(&result[0].xml).expect("utf8");
        assert!(xml.contains("UnrelatedUnprefixed"));
    }

    #[test]
    fn removes_owned_child_element_subtree() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/">
<plus:DataMining>some-claim</plus:DataMining>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert!(result.is_empty());
    }

    #[test]
    fn preserves_unrelated_child_before_and_after_owned_child() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/"
                xmlns:dc="http://purl.org/dc/elements/1.1/">
<dc:creator>BeforeOwner</dc:creator>
<plus:DataMining>owned</plus:DataMining>
<dc:rights>AfterOwner</dc:rights>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert_eq!(result.len(), 1);
        let xml = std::str::from_utf8(&result[0].xml).expect("utf8");
        assert!(xml.contains("BeforeOwner"));
        assert!(xml.contains("AfterOwner"));
        assert!(!xml.contains("owned"));
    }

    #[test]
    fn preserves_nested_unrelated_elements_and_text() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/">
<dc:rights>
<rdf:Alt>
<rdf:li xml:lang="x-default">Nested Text</rdf:li>
</rdf:Alt>
</dc:rights>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert_eq!(result.len(), 1);
        let xml = std::str::from_utf8(&result[0].xml).expect("utf8");
        assert!(xml.contains("Nested Text"));
    }

    #[test]
    fn preserves_attribute_value_containing_greater_than() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"
                dc:rights="A &gt; B"/>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert_eq!(result.len(), 1);
        let xml = std::str::from_utf8(&result[0].xml).expect("utf8");
        assert!(xml.contains("A &gt; B"));
    }

    #[test]
    fn preserves_comments_and_processing_instructions_where_supported() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<!-- a comment -->
<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<rdf:RDF>
<rdf:Description rdf:about=""/>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let _ = filter_xmp_packet(&packet).expect("should parse with comments/PIs");
    }

    #[test]
    fn accepts_doctype_events() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE x:xmpmeta>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF><rdf:Description rdf:about=""/></rdf:RDF>
</x:xmpmeta>"#
            .as_bytes();
        assert_eq!(filter_xmp_packet(packet).unwrap().len(), 1);
        let merged = merge_preserved_descriptions(packet, &[]).unwrap();
        assert!(String::from_utf8(merged)
            .unwrap()
            .contains("<!DOCTYPE x:xmpmeta>"));
    }

    #[test]
    fn rejects_invalid_utf8() {
        let bad: &[u8] = &[0xFF, 0xFE, 0x00, 0x3C];
        let result = filter_xmp_packet(bad);
        assert!(result.is_err(), "non-UTF8 must fail");
    }

    #[test]
    fn rejects_unclosed_description() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description rdf:about="">
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet);
        assert!(result.is_err(), "unclosed rdf:Description must fail");
    }

    #[test]
    fn rejects_mismatched_end_tag() {
        let packet = build_packet(r#"<rdf:Description></OtherDesc></rdf:RDF>"#);
        let result = filter_xmp_packet(&packet);
        assert!(result.is_err(), "mismatched end tag must fail");
    }

    #[test]
    fn rejects_truncated_owned_element() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/">
<plus:DataMining>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet);
        assert!(result.is_err(), "truncated owned element must fail");
    }

    #[test]
    fn owned_only_description_is_removed() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/">
<plus:DataMining>X</plus:DataMining>
<plus:OtherConstraints>Y</plus:OtherConstraints>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert!(result.is_empty(), "owned-only description must be removed");
    }

    #[test]
    fn mixed_description_is_returned_without_owned_fields() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/"
                xmlns:dc="http://purl.org/dc/elements/1.1/">
<dc:creator>Alice</dc:creator>
<plus:DataMining>claim</plus:DataMining>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert_eq!(result.len(), 1);
        let xml = std::str::from_utf8(&result[0].xml).expect("utf8");
        assert!(xml.contains("Alice"));
        assert!(!xml.contains("claim"));
        assert!(!xml.contains("plus:DataMining"));
    }

    #[test]
    fn mixed_empty_description_attributes_are_returned_without_owned_fields() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"
xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/"
dc:creator="Alice"
plus:DataMining="old-claim"/></rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert_eq!(result.len(), 1, "got {:?}", result);
        let xml = std::str::from_utf8(&result[0].xml).expect("utf8");
        assert!(xml.contains("Alice"));
        assert!(!xml.contains("old-claim"));
        assert!(!xml.contains("plus:DataMining"));
    }

    fn assert_rdf_qualified(xml: &[u8]) {
        let packet_str = std::str::from_utf8(xml).expect("utf8");
        let mut reader = NsReader::from_str(packet_str);
        let mut buf = Vec::new();
        let mut found_rdf_desc = false;
        loop {
            let event = reader.read_event_into(&mut buf).expect("parse");
            match event {
                Event::Start(s) | Event::Empty(s) => {
                    let (resolve, _) = reader.resolver().resolve_element(s.name());
                    if let ResolveResult::Bound(ns) = resolve {
                        let ns_str = ns.as_ref();
                        if local_name_eq(s.local_name().as_ref(), "Description")
                            && ns_str == RDF_NAMESPACE.as_bytes()
                        {
                            found_rdf_desc = true;
                        }
                    }
                }
                Event::Eof => break,
                _ => {}
            }
        }
        assert!(
            found_rdf_desc,
            "rdf:Description (RDF namespace) not found in: {}",
            packet_str
        );
    }

    #[test]
    fn preserved_description_remains_rdf_qualified() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description rdf:about="">
<dc:creator xmlns:dc="http://purl.org/dc/elements/1.1/">Example</dc:creator>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert_eq!(result.len(), 1);
        assert_rdf_qualified(&result[0].xml);
    }

    #[test]
    fn preserved_description_reparses_as_rdf_description() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"
dc:creator="Example"/>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert_eq!(result.len(), 1);
        let xml = std::str::from_utf8(&result[0].xml).expect("utf8");
        let mut reader = NsReader::from_str(xml);
        let mut buf = Vec::new();
        let mut found = false;
        loop {
            let event = reader.read_event_into(&mut buf).expect("reparse");
            match event {
                Event::Empty(s) => {
                    let (resolve, _) = reader.resolver().resolve_element(s.name());
                    if let ResolveResult::Bound(ns) = resolve {
                        if ns.as_ref() == RDF_NAMESPACE.as_bytes()
                            && local_name_eq(s.local_name().as_ref(), "Description")
                        {
                            found = true;
                        }
                    }
                }
                Event::Eof => break,
                _ => {}
            }
        }
        assert!(
            found,
            "preserved description did not reparse as RDF Description"
        );
    }

    #[test]
    fn preserved_description_outer_namespace_becomes_self_contained() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
            xmlns:dc="http://purl.org/dc/elements/1.1/">
<rdf:RDF>
<rdf:Description rdf:about="">
<dc:creator>OuterNsCreator</dc:creator>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert_eq!(result.len(), 1);
        let xml = std::str::from_utf8(&result[0].xml).expect("utf8");
        assert!(
            xml.contains("xmlns:dc"),
            "dc namespace must be self-contained: {}",
            xml
        );
        let reader = NsReader::from_str(xml);
        let mut buf = Vec::new();
        let mut reader = reader;
        loop {
            let event = reader.read_event_into(&mut buf).expect("reparse");
            if let Event::Eof = event {
                break;
            }
        }
    }

    #[test]
    fn alternate_rdf_prefix_normalizes_without_semantic_loss() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<r:Description xmlns:r="http://www.w3.org/1999/02/22-rdf-syntax-ns#" rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" dc:creator="Example"/>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert_eq!(result.len(), 1);
        let xml = std::str::from_utf8(&result[0].xml).expect("utf8");
        assert!(xml.contains("Example"), "value must survive: {}", xml);
        assert_rdf_qualified(&result[0].xml);
    }

    #[test]
    fn owned_other_constraints_with_rdf_alt_is_removed_whole() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/">
<plus:OtherConstraints>
<rdf:Alt>
<rdf:li xml:lang="x-default">old constraints</rdf:li>
</rdf:Alt>
</plus:OtherConstraints>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert!(
            result.is_empty(),
            "all-owned description must be removed: {:?}",
            result
        );
    }

    #[test]
    fn owned_data_mining_with_nested_rdf_structure_is_removed_whole() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/">
<plus:DataMining>
<rdf:Seq>
<rdf:li>claim</rdf:li>
</rdf:Seq>
</plus:DataMining>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert!(
            result.is_empty(),
            "all-owned description must be removed: {:?}",
            result
        );
    }

    #[test]
    fn owned_subtree_between_two_unrelated_children_preserves_both_neighbors() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/"
                xmlns:dc="http://purl.org/dc/elements/1.1/">
<dc:creator>BeforeNeighbor</dc:creator>
<plus:DataMining>
<rdf:Seq>
<rdf:li>secret</rdf:li>
</rdf:Seq>
</plus:DataMining>
<dc:rights>AfterNeighbor</dc:rights>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        let xml = std::str::from_utf8(&result[0].xml).expect("utf8");
        assert!(xml.contains("BeforeNeighbor"));
        assert!(xml.contains("AfterNeighbor"));
        assert!(!xml.contains("secret"));
    }

    #[test]
    fn owned_subtree_with_nested_same_local_wrong_namespace_still_removed_whole() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/">
<plus:DataMining>
<other:DataMining xmlns:other="http://example.com/other/">nestedWrong</other:DataMining>
</plus:DataMining>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        assert!(
            result.is_empty(),
            "all-owned description must be removed: {:?}",
            result
        );
    }

    #[test]
    fn owned_empty_element_removed_without_affecting_following_sibling() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/"
                xmlns:dc="http://purl.org/dc/elements/1.1/">
<dc:creator>Before</dc:creator>
<plus:DataMining/>
<dc:rights>After</dc:rights>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        let xml = std::str::from_utf8(&result[0].xml).expect("utf8");
        assert!(xml.contains("Before"));
        assert!(xml.contains("After"));
        assert!(!xml.contains("DataMining"));
    }

    #[test]
    fn owned_nested_depth_returns_to_zero_exactly_once() {
        let packet = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:RDF>
<rdf:Description xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/"
                xmlns:dc="http://purl.org/dc/elements/1.1/">
<plus:DataMining>
<rdf:Alt>
<rdf:li xml:lang="x-default">deep</rdf:li>
</rdf:Alt>
</plus:DataMining>
<dc:creator>AfterDepth</dc:creator>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>"#
            .as_bytes()
            .to_vec();
        let result = filter_xmp_packet(&packet).expect("should parse");
        let xml = std::str::from_utf8(&result[0].xml).expect("utf8");
        assert!(xml.contains("AfterDepth"));
        assert!(!xml.contains("deep"));
        assert!(!xml.contains("DataMining"));
    }

    #[test]
    fn filter_accepts_xml_references_in_unrelated_text() {
        let packet = build_packet(
            r#"<rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>A &amp; B &lt; C &gt; D &apos;Q&apos; &quot;Q&quot; &#169; &#x1F642;</dc:title></rdf:Description>"#,
        );
        let result = filter_xmp_packet(&packet).expect("valid XML references should parse");
        let xml = String::from_utf8(result[0].xml.clone()).expect("UTF-8");
        assert!(
            xml.contains("A &amp; B &lt; C &gt; D 'Q' \"Q\" © 🙂"),
            "{xml}"
        );
    }

    #[test]
    fn merge_accepts_xml_references_and_reparses() {
        let packet = build_packet(
            r#"<rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>A &amp; B &#169; &#x1F642;</dc:title></rdf:Description>"#,
        );
        let output = merge_preserved_descriptions(&packet, &[]).expect("references should merge");
        let xml = String::from_utf8(output).expect("UTF-8");
        assert!(xml.contains("A &amp; B © 🙂"), "{xml}");
        let mut reader = NsReader::from_str(&xml);
        let mut buf = Vec::new();
        loop {
            if matches!(
                reader.read_event_into(&mut buf).expect("reparse"),
                Event::Eof
            ) {
                break;
            }
            buf.clear();
        }
    }

    #[test]
    fn unknown_named_entity_is_rejected() {
        let packet = build_packet(
            r#"<rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>A &companyName;</dc:title></rdf:Description>"#,
        );
        assert!(filter_xmp_packet(&packet).is_err());
        assert!(merge_preserved_descriptions(&packet, &[]).is_err());
    }

    #[test]
    fn invalid_numeric_reference_is_rejected() {
        for reference in ["&#0;", "&#x0;", "&#x110000;", "&#xZZ;"] {
            let packet = build_packet(&format!(
                r#"<rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>A {reference}</dc:title></rdf:Description>"#
            ));
            assert!(
                filter_xmp_packet(&packet).is_err(),
                "filter accepted {reference}"
            );
            assert!(
                merge_preserved_descriptions(&packet, &[]).is_err(),
                "merge accepted {reference}"
            );
        }
    }

    #[test]
    fn merge_attribute_references_are_decoded_before_escaping() {
        let packet = build_packet(
            r#"<rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:title="A &amp; B &#169; &#x1F642;"/>"#,
        );
        let output = merge_preserved_descriptions(&packet, &[]).expect("attribute should merge");
        let xml = String::from_utf8(output).expect("UTF-8");
        assert!(xml.contains("dc:title=\"A &amp; B © 🙂\""));
        assert!(!xml.contains("&amp;amp;"));
    }

    #[test]
    fn owned_nested_rdf_description_does_not_close_outer_description() {
        let packet = build_packet(
            r#"<rdf:Description xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/"><plus:OtherConstraints><rdf:Description><rdf:value>owned &amp; nested</rdf:value><!-- owned comment --><?owned test?></rdf:Description></plus:OtherConstraints><dc:title>must survive</dc:title></rdf:Description>"#,
        );
        let result = filter_xmp_packet(&packet).expect("nested owned RDF should parse");
        assert_eq!(result.len(), 1);
        let xml = String::from_utf8(result[0].xml.clone()).expect("UTF-8");
        assert!(xml.contains("must survive"));
        assert!(!xml.contains("owned"));
        assert!(!xml.contains("rdf:value"));
        let mut reader = NsReader::from_str(&xml);
        let mut buf = Vec::new();
        loop {
            if matches!(
                reader.read_event_into(&mut buf).expect("reparse"),
                Event::Eof
            ) {
                break;
            }
            buf.clear();
        }
    }

    #[test]
    fn a_comment_containing_a_double_hyphen_is_rejected() {
        let packet = build_packet(
            r#"<rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><!--a--b--><dc:title>t</dc:title></rdf:Description>"#,
        );
        assert!(
            filter_xmp_packet(&packet).is_err(),
            "an unrepresentable comment must not be preserved"
        );
    }

    #[test]
    fn unrelated_comments_and_processing_instructions_are_preserved() {
        let packet = build_packet(
            r#"<rdf:Description xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/"><plus:OtherConstraints><!-- owned comment --><?owned test?><rdf:Description/></plus:OtherConstraints><!-- unrelated comment --><?unrelated test?><dc:title>survives</dc:title></rdf:Description>"#,
        );
        let result = filter_xmp_packet(&packet).expect("comments and PIs should parse");
        let xml = String::from_utf8(result[0].xml.clone()).expect("UTF-8");
        assert!(xml.contains("unrelated comment"));
        assert!(xml.contains("unrelated test"));
        assert!(!xml.contains("owned comment"));
        assert!(!xml.contains("owned test"));
    }

    #[test]
    fn xmp_depth_flat_snippet_within_limit() {
        let xmp = r#"plus:DataMining="DMI-PROHIBITED-AIMLTRAINING""#;
        assert!(xmp_depth_within_limit(xmp, 32));
    }

    #[test]
    fn xmp_depth_self_closing_does_not_increase() {
        let xmp = r#"<a/><b/><c>text</c>"#;
        assert!(xmp_depth_within_limit(xmp, 1));
    }

    #[test]
    fn xmp_depth_malformed_no_closing_gt() {
        let xmp = r#"<tag without closing"#;
        assert!(xmp_depth_within_limit(xmp, 1));
    }

    #[test]
    fn xmp_depth_ignores_processing_instructions_and_comments() {
        let xmp = "<?xpacket begin=\"\u{FEFF}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n                    <!-- created by a tool -->\n                    <a><b>text</b></a>\n                    <?xpacket end=\"w\"?>";
        assert!(xmp_depth_within_limit(xmp, 2));
    }

    #[test]
    fn extract_properties_reports_depth_exceeded() {
        let xmp = r#"<a><b><c><plus:DataMining>Allowed</plus:DataMining></c></b></a>"#;
        let extracted = extract_xmp_properties(xmp, Some(2));
        assert!(extracted.depth_exceeded);
        assert!(extracted.plus_data_mining_element.is_none());
    }

    #[test]
    fn decode_entities_once_does_not_double_decode() {
        assert_eq!(
            decode_entities_once("&amp;lt;script&amp;gt;"),
            "&lt;script&gt;"
        );
        assert_eq!(decode_entities_once("&amp;"), "&");
        assert_eq!(decode_entities_once("&amp;amp;"), "&amp;");
        assert_eq!(decode_entities_once("a &lt; b &gt; c"), "a < b > c");
    }

    #[test]
    fn extract_properties_reads_attributed_seq_and_alt_items() {
        let xmp = r#"<rdf:Description xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:xmpRights="http://ns.adobe.com/xap/1.0/rights/"><dc:creator><rdf:Seq><rdf:li xml:lang="x-default">Author</rdf:li></rdf:Seq></dc:creator><xmpRights:UsageTerms><rdf:Alt><rdf:li xml:lang="x-default">Terms</rdf:li></rdf:Alt></xmpRights:UsageTerms></rdf:Description>"#;
        let extracted = extract_xmp_properties(xmp, None);
        assert_eq!(extracted.dc_creator.as_deref(), Some("Author"));
        assert_eq!(extracted.xmp_rights_usage_terms.as_deref(), Some("Terms"));
    }

    #[test]
    fn extract_properties_resolves_bound_alternate_prefixes() {
        let xmp = r#"<rdf:Description xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:p="http://ns.useplus.org/ldf/xmp/1.0/" xmlns:s="https://github.com/eggstack/stegoeggo" xmlns:i="http://iptc.org/std/Iptc4xmpExt/2008-02-29/" p:DataMining="DMI-ALLOWED" s:ProtectionSeed="42" i:DMI-Prohibited="ProhibitedAiMlTraining"/>"#;
        let extracted = extract_xmp_properties(xmp, None);
        assert_eq!(
            extracted.plus_data_mining_attr.as_deref(),
            Some("DMI-ALLOWED")
        );
        assert_eq!(extracted.protection_seed.as_deref(), Some("42"));
        assert_eq!(
            extracted.iptc_dmi_prohibited.as_deref(),
            Some("ProhibitedAiMlTraining")
        );
    }

    #[test]
    fn extract_properties_decodes_cdata_and_entities_once() {
        let xmp = r#"<rdf:Description xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:xmpRights="http://ns.adobe.com/xap/1.0/rights/"><dc:rights><rdf:Alt><rdf:li>Acme &amp;amp; Co</rdf:li></rdf:Alt></dc:rights><xmpRights:WebStatement><![CDATA[https://example.com/?a=1&b=2]]></xmpRights:WebStatement></rdf:Description>"#;
        let extracted = extract_xmp_properties(xmp, None);
        assert_eq!(extracted.dc_rights.as_deref(), Some("Acme &amp; Co"));
        assert_eq!(
            extracted.xmp_rights_web_statement.as_deref(),
            Some("https://example.com/?a=1&b=2")
        );
    }

    #[test]
    fn extract_properties_resists_embedded_quote_manipulation() {
        let xmp = r#"<x plus:DataMining="DMI-PROHIBITED"junk"/>"#;
        let extracted = extract_xmp_properties(xmp, None);
        assert_eq!(
            extracted.plus_data_mining_attr.as_deref(),
            Some("DMI-PROHIBITED\"junk")
        );
        let plain = r#"<x plus:DataMining="DMI-PROHIBITED-GENAI"/>"#;
        let extracted = extract_xmp_properties(plain, None);
        assert_eq!(
            extracted.plus_data_mining_attr.as_deref(),
            Some("DMI-PROHIBITED-GENAI")
        );
    }

    #[test]
    fn extract_properties_recovers_attributes_from_malformed_markup() {
        let xmp = r#"<rdf:Description plus:DataMining="DMI-ALLOWED" broken"#;
        let extracted = extract_xmp_properties(xmp, None);
        assert_eq!(
            extracted.plus_data_mining_attr.as_deref(),
            Some("DMI-ALLOWED")
        );
    }

    #[test]
    fn extract_properties_reads_protection_seed_from_canonical_snippet() {
        let extracted = extract_xmp_properties(r#"stegoeggo:ProtectionSeed="77""#, None);
        assert_eq!(extracted.protection_seed.as_deref(), Some("77"));
    }

    #[test]
    fn extract_properties_strips_jpeg_xmp_header() {
        let xmp = "http://ns.adobe.com/xap/1.0/\u{0}<rdf:Description xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:creator><rdf:Seq><rdf:li>Author</rdf:li></rdf:Seq></dc:creator></rdf:Description>";
        let extracted = extract_xmp_properties(xmp, None);
        assert_eq!(extracted.dc_creator.as_deref(), Some("Author"));
    }

    #[test]
    fn extract_properties_reads_tdm_reserve_regardless_of_binding() {
        let xmp = r#"<rdf:Description xmlns:tdm="urn:unrelated" tdm:reserve_tdm="1"/>"#;
        let extracted = extract_xmp_properties(xmp, None);
        assert_eq!(extracted.tdm_reserve_tdm.as_deref(), Some("1"));
    }

    #[test]
    fn extract_properties_keeps_first_value_for_duplicate_fields() {
        let xmp = r#"<rdf:Description xmlns:xmpRights="http://ns.adobe.com/xap/1.0/rights/"><xmpRights:WebStatement>first</xmpRights:WebStatement><xmpRights:WebStatement>second</xmpRights:WebStatement></rdf:Description>"#;
        let extracted = extract_xmp_properties(xmp, None);
        assert_eq!(extracted.xmp_rights_web_statement.as_deref(), Some("first"));
    }
}

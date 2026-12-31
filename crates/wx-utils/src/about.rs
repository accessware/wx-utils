use wxdragon::prelude::*;

/// The app's about box, in the platform's own style. Set the fields you have, then [`show`](Self::show) it.
pub struct AboutBoxBuilder<'a> {
	parent: &'a Frame,
	name: Option<String>,
	version: Option<String>,
	description: Option<String>,
	copyright: Option<String>,
	website: Option<String>,
	licence: Option<String>,
	developers: Vec<String>,
	translators: Vec<String>,
	artists: Vec<String>,
	doc_writers: Vec<String>,
}

impl<'a> AboutBoxBuilder<'a> {
	#[must_use]
	pub const fn new(parent: &'a Frame) -> Self {
		Self {
			parent,
			name: None,
			version: None,
			description: None,
			copyright: None,
			website: None,
			licence: None,
			developers: Vec::new(),
			translators: Vec::new(),
			artists: Vec::new(),
			doc_writers: Vec::new(),
		}
	}

	#[must_use]
	pub fn name(mut self, name: impl Into<String>) -> Self {
		self.name = Some(name.into());
		self
	}

	#[must_use]
	pub fn version(mut self, version: impl Into<String>) -> Self {
		self.version = Some(version.into());
		self
	}

	#[must_use]
	pub fn description(mut self, desc: impl Into<String>) -> Self {
		self.description = Some(desc.into());
		self
	}

	#[must_use]
	pub fn copyright(mut self, copyright: impl Into<String>) -> Self {
		self.copyright = Some(copyright.into());
		self
	}

	#[must_use]
	pub fn website(mut self, url: impl Into<String>) -> Self {
		self.website = Some(url.into());
		self
	}

	/// Sets the license text shown in the dialog.
	///
	/// Platforms that offer a native about box do not have a place for this, so setting it makes
	/// wxWidgets fall back to its own dialog. That is already the case once developers or a
	/// website are set, so it costs nothing alongside those.
	#[must_use]
	pub fn licence(mut self, licence: impl Into<String>) -> Self {
		self.licence = Some(licence.into());
		self
	}

	#[must_use]
	pub fn add_developer(mut self, dev: impl Into<String>) -> Self {
		self.developers.push(dev.into());
		self
	}

	/// Credits someone who translated the application, listed under their own heading in the
	/// dialog rather than mixed in with the developers.
	#[must_use]
	pub fn add_translator(mut self, translator: impl Into<String>) -> Self {
		self.translators.push(translator.into());
		self
	}

	#[must_use]
	pub fn add_artist(mut self, artist: impl Into<String>) -> Self {
		self.artists.push(artist.into());
		self
	}

	/// Credits someone who wrote the documentation.
	#[must_use]
	pub fn add_doc_writer(mut self, writer: impl Into<String>) -> Self {
		self.doc_writers.push(writer.into());
		self
	}

	/// Shows the box, which is modal on some platforms and not on others.
	///
	/// NUL characters are left out, since wxWidgets takes the text as C strings.
	pub fn show(self) {
		type Set = fn(&mut AboutDialogInfo, &str);
		let mut info = AboutDialogInfo::new();
		let mut set = |values: Vec<String>, set: Set| {
			for value in values {
				set(&mut info, &value.replace('\0', ""));
			}
		};
		set(Vec::from_iter(self.name), AboutDialogInfo::set_name);
		set(Vec::from_iter(self.version), AboutDialogInfo::set_version);
		set(Vec::from_iter(self.description), AboutDialogInfo::set_description);
		set(Vec::from_iter(self.copyright), AboutDialogInfo::set_copyright);
		set(Vec::from_iter(self.website), AboutDialogInfo::set_website);
		set(Vec::from_iter(self.licence), AboutDialogInfo::set_licence);
		set(self.developers, AboutDialogInfo::add_developer);
		set(self.translators, AboutDialogInfo::add_translator);
		set(self.artists, AboutDialogInfo::add_artist);
		set(self.doc_writers, AboutDialogInfo::add_doc_writer);
		show_about_box(&info, Some(self.parent));
	}
}

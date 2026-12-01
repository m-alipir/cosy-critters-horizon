mod simulation;

use mod_api::{
    ClientHost, ClientLevelUnloadEvent, ClientResourcesReloadedEvent, ClientSetupEvent,
    ClientTickPostEvent, Command, CommandEvent, Flow, Hooks, Identifier, ModelRef, PipelineBlend,
    PipelineQuad, PipelineTexture, RegisterClientCommandsEvent, RegisterRenderPipelinesEvent,
    Registrar, RegistrationContext, RenderPipeline, RenderPipelineRef, SettingSpec,
    StandaloneModelsEvent, SubmitCustomGeometryEvent, Text, WorldDepth,
};
use simulation::{Scene, Vec3};
use std::{array, sync::Mutex};

const BIRD_SPRITES: [&str; 8] = [
    "crow_left",
    "crow_right",
    "crow_checking_left",
    "crow_checking_right",
    "crow_flying_left_0",
    "crow_flying_left_1",
    "crow_flying_right_0",
    "crow_flying_right_1",
];
const SPRITES: [&str; 5] = [
    "moth_0",
    "moth_1",
    "spider_crawling_0",
    "spider_crawling_1",
    "hat_man",
];
const SETTINGS: [(&str, &str, bool); 4] = [
    ("birds", "cosycritters.setting.birds", true),
    ("moths", "cosycritters.setting.moths", true),
    ("spiders", "cosycritters.setting.spiders", true),
    ("hat_man", "cosycritters.setting.hat_man", false),
];

#[derive(Default)]
struct Critters {
    scene: Mutex<Scene>,
    birds: Mutex<[Option<ModelRef>; BIRD_SPRITES.len()]>,
    pipelines: Mutex<[Option<RenderPipelineRef>; SPRITES.len()]>,
}

fn id(path: &str) -> Identifier {
    Identifier::parse(&format!("cosycritters:{path}")).expect("static identifier")
}

impl Critters {
    fn load_draw_assets(&self, host: &dyn ClientHost) {
        *self.birds.lock().unwrap() = BIRD_SPRITES.map(|sprite| {
            host.render_assets()
                .model(&id(&format!("block/{sprite}")))
                .ok()
        });
        *self.pipelines.lock().unwrap() =
            SPRITES.map(|sprite| host.render_assets().render_pipeline(&id(sprite)).ok());
    }
}

#[mod_api::horizon_mod]
impl Hooks for Critters {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        for (key, label, default) in SETTINGS {
            let _ = registrar.register_setting(SettingSpec::toggle(key, label, default));
        }
    }

    fn register_client_commands(
        &self,
        _: &mut dyn ClientHost,
        event: &mut RegisterClientCommandsEvent<'_>,
    ) {
        event.commands.push(Command::new("cosycritters debug"));
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        if event.command != "cosycritters debug" {
            return Flow::Continue;
        }
        let counts = self.scene.lock().unwrap().counts();
        let _ = host.chat_line(Text::translate(
            "cosycritters.debug",
            counts.map(|n| Text::literal(n.to_string())).into(),
        ));
        Flow::Cancel
    }

    fn register_render_pipelines(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterRenderPipelinesEvent<'_>,
    ) {
        for sprite in SPRITES {
            event.pipelines.push(
                RenderPipeline::new(
                    id(sprite),
                    id("critter"),
                    PipelineBlend::Translucent,
                    WorldDepth::Tested,
                )
                .textured(PipelineTexture::Sprite(id(&format!("block/{sprite}")))),
            );
        }
    }

    fn standalone_models(&self, _: &RegistrationContext, event: &mut StandaloneModelsEvent<'_>) {
        event
            .models
            .extend(BIRD_SPRITES.map(|sprite| format!("cosycritters:block/{sprite}")));
    }

    fn client_setup(&self, host: &mut dyn ClientHost, _: &mut ClientSetupEvent) {
        self.load_draw_assets(host);
    }

    fn client_resources_reloaded(
        &self,
        host: &mut dyn ClientHost,
        _: &mut ClientResourcesReloadedEvent,
    ) {
        self.load_draw_assets(host);
    }

    fn client_level_unload(&self, _: &mut dyn ClientHost, _: &mut ClientLevelUnloadEvent<'_>) {
        *self.scene.lock().unwrap() = Scene::default();
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        if !host.is_paused() {
            self.scene.lock().unwrap().tick(host);
        }
    }

    fn submit_custom_geometry(
        &self,
        host: &dyn ClientHost,
        event: &mut SubmitCustomGeometryEvent<'_>,
    ) {
        let Some(camera) = host.camera() else { return };
        let right = Vec3::from([camera.view[0], camera.view[4], camera.view[8]].map(f64::from));
        let up = Vec3::from([camera.view[1], camera.view[5], camera.view[9]].map(f64::from));
        let mut birds = array::from_fn(|_| Vec::new());
        let mut batches: [Vec<PipelineQuad>; SPRITES.len()] = array::from_fn(|_| Vec::new());
        self.scene.lock().unwrap().draw(
            event.view.camera.into(),
            right,
            up,
            f64::from(event.view.partial_tick.clamp(0.0, 1.0)),
            &mut birds,
            &mut batches,
        );
        for (model, copies) in self.birds.lock().unwrap().iter().zip(birds) {
            if let Some(model) = model.filter(|_| !copies.is_empty()) {
                let _ = event.draw.draw_model_instances(model, &copies);
            }
        }
        for (pipeline, quads) in self.pipelines.lock().unwrap().iter().zip(batches) {
            if let Some(pipeline) = pipeline.filter(|_| !quads.is_empty()) {
                let _ = event.draw.pipeline_quads(pipeline, &quads);
            }
        }
    }
}

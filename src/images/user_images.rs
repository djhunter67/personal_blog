use std::str::FromStr;

use actix_web::{
    HttpRequest, HttpResponse, delete, get,
    web::{self, Data},
};
use askama::Template;
use base64::{Engine, engine::general_purpose};
use futures::TryStreamExt;
use mongodb::bson::{self, oid};
use redis::aio;
use tracing::instrument;

use crate::{
    endpoints::templates::{AssignImageTemplate, ImagesTemplate},
    images::Image,
    models::{mongo, redis_conf},
};

#[allow(clippy::future_not_send)]
#[instrument(
    name = "User Deletes a submitted blog",
    level = "info",
    target = "User Images",
    skip(req, mongo_client, redis_client)
)]
#[delete("/delete_image/{image_id}")]
pub async fn delete_image(
    mongo_client: Data<mongodb::Client>,
    redis_client: Data<aio::ConnectionManager>,
    req: HttpRequest,
    image_id: web::Path<String>,
) -> HttpResponse {
    tracing::info!("Deleting an uploaded image");

    let user_oid = match redis_conf::authenticated_user_id(&req, &mongo_client, &redis_client).await
    {
        Ok(user_oid) => user_oid,
        Err(err) => {
            tracing::error!(?err, "Unable to authenticate the user");
            return HttpResponse::Unauthorized().finish();
        }
    };

    tracing::warn!("The image ID found: {image_id}");

    let image_id = match oid::ObjectId::from_str(&image_id) {
        Ok(val) => val,
        Err(err) => {
            tracing::warn!("Invalid image identification: {err}");
            return HttpResponse::NotAcceptable().json(format!("{err}"));
        }
    };

    tracing::warn!("The oid of the User trying to delete: {user_oid:#?}");

    // Get all of the images for this user
    let db = mongo::establish_connection(&mongo_client)
        .await
        .expect("mongo error")
        .collection::<Image>("Images");

    tracing::warn!("user oid: {}", user_oid);

    let filter = bson::doc! {
        "source": {"$exists": true },
        "_id":  image_id ,
    };

    // Delete the image
    match db.delete_one(filter).await {
        Ok(result) => {
            tracing::warn!("DB result: {}", result.deleted_count.gt(&0));
        }
        Err(err) => {
            tracing::error!("Failed to delete the image: {err:#?}");
            return HttpResponse::InternalServerError().json(format!("{err}"));
        }
    }

    let filter = bson::doc! {
        "user_id": user_oid
    };

    let mut cursor = match db.find(filter).await {
        Ok(data) => data,
        Err(err) => {
            tracing::error!("Unable to query all of the images: {err}");
            return HttpResponse::InternalServerError().json("{err:#?}");
        }
    };

    let mut image_binary: Vec<String> = vec![];
    let mut image_id: Vec<oid::ObjectId> = vec![];

    while let Ok(Some(image)) = cursor.try_next().await {
        tracing::info!("Loaded an image");
        let encoded: String = general_purpose::STANDARD.encode(&image.source.bytes);
        image_binary.push(encoded);
        image_id.push(image.id);
    }

    let template = ImagesTemplate {
        image_binary,
        image_id,
    };

    let render = template.render().expect("failed to render");

    HttpResponse::Ok().body(render)
}

#[allow(clippy::future_not_send)]
#[instrument(
    name = "User Deletes a submitted blog",
    level = "info",
    target = "User Images",
    skip(req, mongo_client, redis_client)
)]
#[get("/images_page")]
pub async fn images_page(
    mongo_client: Data<mongodb::Client>,
    redis_client: Data<aio::ConnectionManager>,
    req: HttpRequest,
    // image_id: web::Path<String>,
) -> HttpResponse {
    let oid = match redis_conf::authenticated_user_id(&req, &mongo_client, &redis_client).await {
        Ok(id) => id,
        Err(err) => {
            tracing::error!("Unable to authorize the user: {err}");
            return HttpResponse::Unauthorized()
                .body(format!("<h1 style='justify-self:center'>{err}</h1>"));
        }
    };

    let db = mongo::establish_connection(&mongo_client)
        .await
        .expect("mongo error")
        .collection::<Image>("Images");

    let filter = bson::doc! {
        "user_id": oid
    };

    tracing::info!("Looking for matching images");
    let mut cursor = match db.find(filter).await {
        Ok(data) => data,
        Err(err) => {
            tracing::error!("Unable to query all of the images: {err}");
            return HttpResponse::InternalServerError().json("{err:#?}");
        }
    };

    let mut image_binary: Vec<String> = vec![];
    let mut image_id: Vec<oid::ObjectId> = vec![];

    while let Ok(Some(image)) = cursor.try_next().await {
        tracing::trace!("Loaded an image");
        let encoded: String = general_purpose::STANDARD.encode(&image.source.bytes);

        // Below is an opportunity for the ID to misalign to the image; A hashmap would work here
        image_binary.push(encoded);
        image_id.push(image.id);
    }

    let template = ImagesTemplate {
        image_binary,
        image_id,
    };

    let render = match template.render() {
        Ok(render) => render,
        Err(err) => {
            tracing::error!("Unable to render the Assign image template: {err}");
            return HttpResponse::InternalServerError()
                .body(format!("<h1 style=align-self:'center'>{err}</h1>"));
        }
    };

    HttpResponse::Ok().body(render)
}

#[allow(clippy::future_not_send)]
#[instrument(
    name = "User Deletes a submitted blog",
    level = "info",
    target = "User Images",
    skip(req, mongo_client, redis_client)
)]
#[get("/assign_image")]
pub async fn assign_image(
    mongo_client: Data<mongodb::Client>,
    redis_client: Data<aio::ConnectionManager>,
    req: HttpRequest,
    // image_id: web::Path<String>,
) -> HttpResponse {
    let _oid = match redis_conf::authenticated_user_id(&req, &mongo_client, &redis_client).await {
        Ok(id) => id,
        Err(err) => {
            tracing::error!("Unable to authorize the user: {err}");
            return HttpResponse::Unauthorized()
                .body(format!("<h1 style='justify-self:center'>{err}</h1>"));
        }
    };

    let template = AssignImageTemplate {};

    let render = match template.render() {
        Ok(render) => render,
        Err(err) => {
            tracing::error!("Unable to render the Assign image template: {err}");
            return HttpResponse::InternalServerError()
                .body(format!("<h1 style=align-self:'center'>{err}</h1>"));
        }
    };

    HttpResponse::Ok().body(render)
}
